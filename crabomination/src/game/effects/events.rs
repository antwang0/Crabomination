//! Helpers for matching game `Event`s against trigger specs and extracting
//! the actor / subject of an event.

use super::EntityRef;
use crate::card::{CardId, CardInstance};
use crate::effect::{EventKind, EventScope, EventSpec};
use crate::game::{GameEvent, GameState};

/// The `(spec.kind, event)` half of [`event_matches_spec`], with the source
/// object optional.
///
/// Three arms read the source (`YourSourceDealtNoncombatDamageEqualToToughness`
/// and the two control-change halves) and answer `true` for `source: None`,
/// so a `None` call is a sound **over-approximation** of whether `event` can
/// reach `spec` at all — what the dispatcher's batch pre-filter asks before
/// evaluating a grant's filter against the whole board. One match serves
/// both callers, so the cheap question can't drift from the exact one.
///
/// `#[inline]` restores the inlining this match had inside
/// `event_matches_spec` (measured: +0.51 M Ir on `fixed` without it); PERF's
/// rule against Ir-justified `#[inline]` is about adding one LTO would apply
/// anyway, not putting one back.
///
/// Two halves, one table: the *variant* half is [`event_kind_bits`] (which
/// kinds a variant can reach at all), the *payload* half the match below,
/// reached only when the variant half passed. The dispatcher ORs the variant
/// half over a batch once, so the pairs no event can reach (PERF `(-129)`)
/// never enter the event loop; sharing the table keeps gate and match in
/// step.
#[inline]
pub(crate) fn event_kind_matches(
    state: &GameState,
    event: &GameEvent,
    spec: &EventSpec,
    source: Option<&CardInstance>,
) -> bool {
    if event_kind_bits(event) & spec.kind.bit() == 0 {
        return false;
    }
    event_payload_matches(state, event, spec, source)
}

/// The kinds `event`'s variant can reach, as a mask of [`EventKind::bit`]s.
/// A kind absent here never matches this event; a kind present still has its
/// payload checked by [`event_payload_matches`]. `_ => 0` is the event
/// variants no printed trigger listens to through this dispatcher.
pub(crate) fn event_kind_bits(event: &GameEvent) -> u128 {
    use EventKind as K;
    use GameEvent as E;
    macro_rules! bits {
        ($($k:expr),+ $(,)?) => { 0u128 $(| const { $k.bit() })+ };
    }
    match event {
        E::PermanentEntered { .. } => bits!(K::EntersBattlefield),
        E::CreatureDied { .. } => bits!(K::CreatureDied, K::PermanentLeavesBattlefield),
        E::PermanentDied { .. } => bits!(K::CreatureOrArtifactDied, K::PermanentDied, K::PermanentLeavesBattlefield),
        E::CreatureSacrificed { .. } => bits!(K::CreatureSacrificed),
        E::PermanentSacrificed { .. } => bits!(K::PermanentSacrificed),
        E::CreatureLeftWithoutDying { .. } => bits!(K::CreatureLeavesBattlefieldNotDying),
        E::PermanentLeftBattlefield { .. } => bits!(K::PermanentLeavesBattlefield),
        E::MonarchChanged { .. } => bits!(K::BecameMonarch),
        E::CardDrawn { .. } => bits!(K::CardDrawn),
        E::FirstCardDrawnThisTurn { .. } => bits!(K::FirstCardDrawnThisTurn),
        E::NthCardDrawnThisTurn { .. } => bits!(K::NthCardDrawnThisTurn(2)),
        E::CardDiscarded { .. } => bits!(K::CardDiscarded, K::PutIntoGraveyardFromHand),
        E::CardPutIntoGraveyardFromHand { .. } => bits!(K::PutIntoGraveyardFromHand),
        E::LandPlayed { .. } => bits!(K::LandPlayed),
        E::SpellCast { .. } => bits!(K::SpellCast),
        E::SpellsCopied { .. } => bits!(K::SpellCopied),
        E::AttackerDeclared(_) => bits!(K::Attacks),
        E::BlockerDeclared { .. } => bits!(
            K::Blocks,
            K::BecomesBlocked,
            K::BlocksNOrMore(0),
            K::BecomesBlockedByNOrMore(0),
        ),
        E::AttackerWentUnblocked { .. } => bits!(K::AttacksAndIsntBlocked),
        E::BecameBlocked { .. } => bits!(K::BecomesBlocked),
        E::Regenerated { .. } => bits!(K::Regenerated),
        E::DamageDealt { .. } => bits!(
            K::DealtDamage,
            K::DealtCombatDamage,
            K::PlayerDealtNoncombatDamage,
            K::YourSourceDealtNoncombatDamageEqualToToughness,
            K::PlayerDamaged,
        ),
        E::LifeGained { .. } => bits!(K::LifeGained),
        E::CardsExiledFromHandOrBy { .. } => bits!(K::CardsExiledFromHandOrByYou),
        E::CreatureFought { .. } => bits!(K::Fights),
        E::DamagePrevented { to_player: Some(_), .. } => bits!(K::DamageToPlayerPrevented),
        E::ScriedOrSurveiled { surveil: false, .. } => bits!(K::ScriedOrSurveiled, K::Scried),
        E::ScriedOrSurveiled { surveil: true, .. } => bits!(K::ScriedOrSurveiled, K::Surveilled),
        E::OpponentCausedYouToDiscard { .. } => bits!(K::OpponentCausedYouToDiscard),
        E::DungeonCompleted { .. } => bits!(K::DungeonCompleted),
        E::Proliferated { .. } => bits!(K::Proliferated),
        E::SagaFinalChapterResolved { .. } => bits!(K::SagaFinalChapterResolved),
        E::Foraged { .. } => bits!(K::Foraged),
        E::Investigated { .. }
        | E::Exploited { .. }
        | E::Enlisted { .. }
        | E::BecameRenowned { .. }
        | E::DieResult { .. }
        | E::Bent { .. }
        | E::SpellCausedLifeGain { .. }
        | E::EchoPaid { .. }
        | E::CumulativeUpkeepPaid { .. }
        | E::StickerPlaced { .. }
        | E::AttractionOpened { .. }
        | E::PrizeClaimed { .. }
        | E::Acted { .. }
        | E::Sought { .. }
        | E::Specialized { .. }
        | E::Conjured { .. }
        | E::DidAtRandom { .. }
        | E::Clashed { .. }
        | E::FacedDilemma { .. }
        | E::RolledToVisitAttractions { .. }
        | E::CardsPutIntoLibrary { .. }
        | E::TappedForTeamwork { .. } => {
            bits!(K::Performed(crate::effect::KeywordAct::Exploited))
        }
        E::ScryPerformed { bottomed, .. } if *bottomed > 0 => {
            bits!(K::Performed(crate::effect::KeywordAct::Exploited))
        }
        E::EvidenceCollected { .. } => bits!(K::EvidenceCollected),
        E::GiftGiven { .. } => bits!(K::GiftGiven),
        E::ClassLevelReached { .. } => bits!(K::ClassLevelReached),
        E::PoisonAdded { .. } | E::PlayerCountersAdded { .. } => bits!(K::PlayerCountersAdded),
        E::RingTempted { .. } => bits!(K::RingTempted),
        E::LifeLost { .. } | E::LifeLostToOwnEffect { .. } => bits!(K::LifeLost),
        E::StepChanged(_) => bits!(K::StepBegins(crate::TurnStep::Untap)),
        E::TurnStarted { .. } => bits!(K::TurnBegins),
        E::CounterAdded { .. } => bits!(
            K::CounterAdded(crate::card::CounterType::PlusOnePlusOne),
            K::AnyCounterAdded,
        ),
        // CR 122.1b — a keyword counter is a counter.
        E::KeywordCounterAdded { .. } => bits!(K::AnyCounterAdded),
        E::CounterRemoved { .. } => {
            bits!(
                K::CounterRemoved(crate::card::CounterType::PlusOnePlusOne),
                K::Performed(crate::effect::KeywordAct::CountersRemoved)
            )
        }
        E::AbilityActivated { mana: false, .. } => bits!(
            K::AbilityActivated,
            K::AbilityActivatedWith(crate::effect::ActivationTrait::Sacrifice),
        ),
        E::AbilityActivated { mana: true, .. } => {
            bits!(K::AbilityActivatedWith(crate::effect::ActivationTrait::Sacrifice))
        }
        E::CardLeftGraveyard { .. } => bits!(K::CardLeftGraveyard),
        E::CardPutIntoGraveyard { .. } => bits!(K::LandPutIntoGraveyard, K::PutIntoGraveyard),
        E::CardMilled { .. } => bits!(K::PutIntoGraveyard, K::CardMilled, K::Milled),
        E::CardMilledAway { .. } => bits!(K::Milled),
        E::CardSurveiledIntoGraveyard { .. } | E::CardRevealedIntoGraveyard { .. } => bits!(K::CardMilled),
        E::CardPutIntoHandFromGraveyard { .. } => bits!(K::PutIntoHandFromGraveyard),
        E::PermanentExiled { .. } => bits!(K::CardExiled),
        // From no zone it names: `game/exile_watch.rs`.
        E::CardExiledFrom { from: 0, .. } => bits!(K::CardExiled),
        E::CardExiledFrom { .. } => bits!(K::CardExiledFrom(0)),
        E::BecameTarget { .. } | E::PlayerBecameTarget { .. } => bits!(K::BecameTarget),
        E::SchemeSetInMotion { .. } => bits!(K::SetInMotion),
        E::ChoseTargets { .. } => bits!(K::ChoseTargets),
        E::CardCycled { .. } => bits!(K::CardCycled),
        E::PermanentDestroyedByEffect { .. } => bits!(K::PermanentDestroyedByEffect),
        E::ManifestedDread { .. } => bits!(K::ManifestedDread),
        E::PermanentUntapped { .. } => bits!(K::BecomesUntapped),
        E::PermanentTapped { .. } => bits!(K::Tapped),
        E::PaidLife { .. } => bits!(K::PaidLife),
        E::VehicleCrewed { .. } | E::MountSaddled { .. } => bits!(K::CrewsOrSaddles { main_phase_only: false }),
        E::RoomFullyUnlocked { .. } => bits!(K::RoomFullyUnlocked),
        E::CommanderPutIntoCommandZone { .. } => bits!(K::CommanderPutIntoCommandZone),
        E::CaseSolved { .. } => bits!(K::CaseSolved),
        E::PermanentPhasedIn { .. } => bits!(K::PhasesIn),
        E::PermanentPhasedOut { .. } => bits!(K::PhasesOut),
        E::CumulativeUpkeepUnpaid { .. } => bits!(K::CumulativeUpkeepUnpaid),
        E::ControlChanged { .. } => bits!(K::GainedControlOfThis, K::LostControl { yours: false }),
        E::Explored { .. } => bits!(K::Explored),
        E::Connived { .. } => bits!(K::Connived),
        E::ExcessNoncombatDamage { .. } | E::ExcessCombatDamage { .. } => {
            bits!(K::DealtExcessDamage { noncombat_only: false })
        }
        E::Discovered { .. } => bits!(K::Discovered),
        E::BecameMonstrous { .. } => bits!(K::BecameMonstrous),
        E::Transformed { .. } => bits!(K::Transformed),
        E::AttractionVisited { .. } => bits!(K::VisitedAttraction),
        E::Mutated { .. } => bits!(K::Mutated),
        E::TurnedFaceUp { .. } => bits!(K::TurnedFaceUp),
        E::TokenCreated { .. } => bits!(K::TokenCreated),
        E::PermanentReturnedToHand { .. } => bits!(K::PermanentReturnedToHand),
        E::SpellCountered { .. } => bits!(K::SpellCountered),
        E::EnergyGained { .. } => bits!(K::EnergyGained),
        E::DiscardedBatch { .. } => bits!(K::DiscardedOneOrMore),
        E::Expended { .. } => bits!(K::Expend),
        E::CommittedCrime { .. } => bits!(K::CommittedCrime),
        E::PlayerSearchedLibrary { .. } => bits!(K::PlayerSearchedLibrary),
        E::LibraryShuffled { .. } => bits!(K::LibraryShuffled),
        E::TappedForMana { .. } => bits!(K::TappedForMana),
        E::CoinFlipWon { .. } | E::ClashWon { .. } => bits!(K::WonContest { clash: false }),
        E::VotingFinished => bits!(K::VotingFinished),
        E::CoinFlipLost { .. } => bits!(K::LostCoinFlip),
        E::DiceRolled { .. } => bits!(K::RolledDice),
        E::PlanarDieRolled { .. } => bits!(K::Performed(crate::effect::KeywordAct::PlanarDieRolled)),
        E::RolledNaturalMax { .. } => bits!(K::RolledNaturalMax),
        E::AuraAttached { .. } => bits!(K::AuraAttached, K::AuraAttachedToAny),
        E::AttachmentMoved { .. } => bits!(K::BecameAttached),
        E::DayNightChanged { .. } => bits!(K::DayNightChanged),
        _ => 0,
    }
}

/// The payload half of [`event_kind_matches`]: the arms whose match is not
/// settled by the variant pair alone. Every pair [`event_kind_bits`] admits
/// and this does not name is a match.
#[inline]
fn event_payload_matches(
    state: &GameState,
    event: &GameEvent,
    spec: &EventSpec,
    source: Option<&CardInstance>,
) -> bool {
    match (&spec.kind, event) {
        (EventKind::BecameTarget, GameEvent::PlayerBecameTarget { .. }) => matches!(
            spec.scope,
            EventScope::YouOrYourPermanentTargetedByOpponent
                | EventScope::YouTargeted
                | EventScope::ChosenPlayerTargeted
                | EventScope::PlayerOrPermanentTargetedByYourAbility
        ),
        // Bug fix: the self-caused twin is heard only by a self-caused
        // listener (Sahir); a plain "whenever you lose life" fired twice.
        (EventKind::LifeLost, GameEvent::LifeLost { .. }) => !spec.self_caused,
        (EventKind::LifeLost, GameEvent::LifeLostToOwnEffect { .. }) => spec.self_caused,
        (
            EventKind::CreatureOrArtifactDied,
            GameEvent::PermanentDied { is_creature, is_artifact, .. },
        ) => *is_creature || *is_artifact,
        // CR 603.6c — a noncreature permanent put into a graveyard left the
        // battlefield too (a sacrificed Treasure or Clue); a creature's leave
        // is its `CreatureDied`, so it isn't heard twice.
        (EventKind::PermanentLeavesBattlefield, GameEvent::PermanentDied { is_creature, .. }) => !*is_creature,
        // Both excess events share the kind's bit; the noncombat-only form
        // (Fall of Cair Andros) skips combat excess.
        (EventKind::DealtExcessDamage { noncombat_only }, GameEvent::ExcessCombatDamage { .. }) => !noncombat_only,
        // Enrage (CR 702.130): keyed on the damaged permanent, so we only
        // match `DamageDealt` events that hit a card (not a player).
        (EventKind::DealtDamage, GameEvent::DamageDealt { to_card, .. }) => to_card.is_some(),
        // Souls of the Faultless — keyed on the damaged permanent, combat only.
        (EventKind::DealtCombatDamage, GameEvent::DamageDealt { to_card, combat, .. }) => {
            to_card.is_some() && *combat
        }
        // Chandra's Spitfire — keyed on a player dealt *noncombat* damage.
        (
            EventKind::PlayerDealtNoncombatDamage,
            GameEvent::DamageDealt { to_player, combat, .. },
        ) => to_player.is_some() && !*combat,
        // Taii Wakeen — a source the watcher controls dealt exactly lethal
        // noncombat damage to a creature (CR 120: measured against the
        // creature's computed toughness at damage time). Out of line: the
        // only `call` in this match, see the helper's doc comment.
        (
            EventKind::YourSourceDealtNoncombatDamageEqualToToughness,
            GameEvent::DamageDealt { .. },
        ) => lethal_noncombat_from_your_source(state, event, source),
        // Any damage to a player, combat or not (Quest for Pure Flame).
        (EventKind::PlayerDamaged, GameEvent::DamageDealt { to_player, .. }) => to_player.is_some(),
        (EventKind::StepBegins(s), GameEvent::StepChanged(got)) => s == got,
        (EventKind::CounterAdded(k), GameEvent::CounterAdded { counter_type, .. }) => {
            counter_type == k
        }
        (EventKind::CounterRemoved(k), GameEvent::CounterRemoved { counter_type, .. }) => {
            counter_type == k
        }
        (
            EventKind::AbilityActivatedWith(t),
            GameEvent::AbilityActivated { exhaust, sacrificed, paid, adapt, ninjutsu, mana, loyalty, power_up, embalm, treasure, boast, outlast, tap_cost, from_graveyard, .. },
        ) => {
            use crate::effect::ActivationTrait as T;
            match t {
                // A mana activation is seen only by the trait that asks for it.
                T::ManaWithoutTap => *mana,
                _ if *mana => false,
                T::Sacrifice => *sacrificed,
                T::LifePaid => *paid > 0 && !*loyalty,
                T::Exhaust => *exhaust,
                T::Adapt => *adapt,
                T::Ninjutsu => *ninjutsu,
                T::Loyalty => *loyalty,
                T::PowerUp => *power_up,
                T::Embalm => *embalm,
                T::TreasureMana => *treasure,
                T::Boast => *boast,
                T::Outlast => *outlast,
                T::NonManaTap => *tap_cost,
                T::FromGraveyard => *from_graveyard,
            }
        }
        (EventKind::LandPutIntoGraveyard, GameEvent::CardPutIntoGraveyard { is_land, .. }) => {
            *is_land
        }
        (EventKind::BecameAttached, GameEvent::AttachmentMoved { attached_to, .. }) => {
            attached_to.is_some()
        }
        // CR 800.4 — the trigger's controller must be the seat that just
        // gained control (Risky Move fires for the new controller only).
        (EventKind::GainedControlOfThis, GameEvent::ControlChanged { card_id, to, .. }) => {
            source.is_none_or(|src| *card_id == src.id && *to == src.controller)
        }
        // CR 800.4 — the losing half. `from != to` is guaranteed by the
        // emitter; `dispatch_triggers_for_events` re-points the trigger's
        // controller at `from`, which is no longer the source's controller.
        (EventKind::LostControl { yours: false }, GameEvent::ControlChanged { card_id, from, to }) => {
            source.is_none_or(|src| *card_id == src.id) && from != to
        }
        (EventKind::LostControl { yours: true }, GameEvent::ControlChanged { card_id, from, to }) => {
            source.is_none_or(|src| *card_id != src.id && *from == src.controller)
                && !state.same_team(*from, *to)
        }
        (EventKind::DayNightChanged, GameEvent::DayNightChanged { was_transition, .. }) => {
            *was_transition
        }
        // One mask bit for every `n`: the count is the payload.
        (EventKind::NthCardDrawnThisTurn(k), GameEvent::NthCardDrawnThisTurn { n, .. }) => {
            u32::from(*k) == *n
        }
        // One mask bit for every origin set: the zone is the payload.
        (EventKind::CardExiledFrom(mask), GameEvent::CardExiledFrom { from, .. }) => mask & from != 0,
        (EventKind::Performed(act), e) => keyword_act_matches(*act, e),
        (EventKind::WonContest { clash }, GameEvent::CoinFlipWon { .. }) => !clash,
        (EventKind::WonContest { clash }, GameEvent::ClashWon { .. }) => *clash,
        _ => true,
    }
}

/// [`EventKind::Performed`]'s payload: which keyword action `event` is.
fn keyword_act_matches(act: crate::effect::KeywordAct, event: &GameEvent) -> bool {
    use crate::effect::KeywordAct as A;
    match (act, event) {
        (A::Investigated { first_only }, GameEvent::Investigated { first_this_turn, .. }) => {
            !first_only || *first_this_turn
        }
        (A::ExploitedNonHuman, GameEvent::Exploited { human, .. }) => !human,
        (A::ExploitedNontoken, GameEvent::Exploited { token, .. }) => !token,
        (A::Exploited, GameEvent::Exploited { .. })
        | (A::Enlisted, GameEvent::Enlisted { .. })
        | (A::BecameRenowned, GameEvent::BecameRenowned { .. })
        | (A::DieResult, GameEvent::DieResult { .. }) => true,
        (A::Bent(want), GameEvent::Bent { kind, .. }) => want.is_none_or(|w| w == *kind),
        (A::SpellCausedLifeGain, GameEvent::SpellCausedLifeGain { .. }) => true,
        (A::EchoPaid, GameEvent::EchoPaid { .. }) => true,
        (A::CumulativeUpkeepPaid, GameEvent::CumulativeUpkeepPaid { .. }) => true,
        (A::StickerPlaced(kinds), GameEvent::StickerPlaced { kind, .. }) => kinds.meets(*kind),
        (A::OpenedAttraction, GameEvent::AttractionOpened { .. }) => true,
        (A::ClaimedPrize, GameEvent::PrizeClaimed { .. }) => true,
        (A::Sought, GameEvent::Sought { .. }) => true,
        (A::PlanarDieRolled, GameEvent::PlanarDieRolled { .. })
        | (A::PlanarBlankRolled, GameEvent::PlanarDieRolled { face: crate::game::types::PlanarFace::Blank, .. }) => true,
        (A::PutIntoHandFromLibrary | A::SoughtCard | A::Devoured | A::FinalChapterTriggered | A::CrankedContraption, GameEvent::Acted { act: did, .. }) => act == *did,
        (A::CountersRemoved, GameEvent::CounterRemoved { .. }) => true,
        (A::Specialized, GameEvent::Specialized { .. }) => true,
        (A::SpecializedFromGraveyard, GameEvent::Specialized { from_graveyard, .. }) => *from_graveyard,
        (A::Conjured, GameEvent::Conjured { .. }) => true,
        (A::DidAtRandom, GameEvent::DidAtRandom { .. }) => true,
        (A::Clashed, GameEvent::Clashed { .. }) => true,
        (A::FacedDilemma, GameEvent::FacedDilemma { .. }) => true,
        (A::RolledToVisit, GameEvent::RolledToVisitAttractions { .. }) => true,
        (A::CardsPutIntoLibrary, GameEvent::CardsPutIntoLibrary { .. }) => true,
        (A::TappedForTeamwork, GameEvent::TappedForTeamwork { .. }) => true,
        (A::ScryBottomed, GameEvent::ScryPerformed { bottomed, .. }) => *bottomed > 0,
        _ => false,
    }
}

/// The one-table form this split replaced, kept verbatim as the test oracle
/// for [`event_kind_matches`]: `variant_and_payload_halves_agree_with_the_
/// reference_table` walks one sample per `GameEvent` variant against one
/// per `EventKind` variant. Add a row to both halves *and* here when a kind
/// or an event grows.
#[cfg(test)]
fn reference_event_kind_matches(
    state: &GameState,
    event: &GameEvent,
    spec: &EventSpec,
    source: Option<&CardInstance>,
) -> bool {
    match (&spec.kind, event) {
        (EventKind::EntersBattlefield, GameEvent::PermanentEntered { .. }) => true,
        (EventKind::CreatureDied, GameEvent::CreatureDied { .. }) => true,
        (
            EventKind::CreatureOrArtifactDied,
            GameEvent::PermanentDied { is_creature, is_artifact, .. },
        ) => *is_creature || *is_artifact,
        (EventKind::PermanentDied, GameEvent::PermanentDied { .. }) => true,
        (EventKind::CreatureSacrificed, GameEvent::CreatureSacrificed { .. }) => true,
        (EventKind::PermanentSacrificed, GameEvent::PermanentSacrificed { .. }) => true,
        (EventKind::PermanentLeavesBattlefield, GameEvent::CreatureDied { .. }) => true,
        (EventKind::PermanentLeavesBattlefield, GameEvent::PermanentDied { is_creature, .. }) => !*is_creature,
        (EventKind::PermanentLeavesBattlefield, GameEvent::PermanentLeftBattlefield { .. }) => true,
        (
            EventKind::CreatureLeavesBattlefieldNotDying,
            GameEvent::CreatureLeftWithoutDying { .. },
        ) => true,
        (EventKind::BecameMonarch, GameEvent::MonarchChanged { .. }) => true,
        (EventKind::CardDrawn, GameEvent::CardDrawn { .. }) => true,
        (EventKind::FirstCardDrawnThisTurn, GameEvent::FirstCardDrawnThisTurn { .. }) => true,
        (EventKind::NthCardDrawnThisTurn(k), GameEvent::NthCardDrawnThisTurn { n, .. }) => u32::from(*k) == *n,
        (EventKind::CardDiscarded, GameEvent::CardDiscarded { .. }) => true,
        (EventKind::PutIntoGraveyardFromHand, GameEvent::CardDiscarded { .. })
        | (EventKind::PutIntoGraveyardFromHand, GameEvent::CardPutIntoGraveyardFromHand { .. }) => true,
        (EventKind::LandPlayed, GameEvent::LandPlayed { .. }) => true,
        (EventKind::SpellCast, GameEvent::SpellCast { .. }) => true,
        (EventKind::SpellCopied, GameEvent::SpellsCopied { .. }) => true,
        (EventKind::Attacks, GameEvent::AttackerDeclared(_)) => true,
        // `Blocks` fires from the blocker's side, `BecomesBlocked` from the
        // attacker's; both come off `BlockerDeclared` and are told apart by
        // `event_card` below.
        (EventKind::Blocks, GameEvent::BlockerDeclared { .. }) => true,
        (EventKind::BecomesBlocked, GameEvent::BlockerDeclared { .. } | GameEvent::BecameBlocked { .. }) => true,
        (EventKind::BlocksNOrMore(_), GameEvent::BlockerDeclared { .. }) => true,
        (EventKind::BecomesBlockedByNOrMore(_), GameEvent::BlockerDeclared { .. }) => true,
        (EventKind::AttacksAndIsntBlocked, GameEvent::AttackerWentUnblocked { .. }) => true,
        (EventKind::Regenerated, GameEvent::Regenerated { .. }) => true,
        // Enrage (CR 702.130): keyed on the damaged permanent, so we only
        // match `DamageDealt` events that hit a card (not a player).
        (EventKind::DealtDamage, GameEvent::DamageDealt { to_card: Some(_), .. }) => true,
        // Souls of the Faultless — keyed on the damaged permanent, combat only.
        (
            EventKind::DealtCombatDamage,
            GameEvent::DamageDealt { to_card: Some(_), combat: true, .. },
        ) => true,
        // Chandra's Spitfire — keyed on a player dealt *noncombat* damage.
        (
            EventKind::PlayerDealtNoncombatDamage,
            GameEvent::DamageDealt { to_player: Some(_), combat: false, .. },
        ) => true,
        // Taii Wakeen — a source the watcher controls dealt exactly lethal
        // noncombat damage to a creature (CR 120, computed toughness at
        // damage time).
        //
        // Out of line, and widened to the bare variant on purpose: it's this
        // kind's only arm (narrow shapes fall to `_ => false` anyway), and a
        // `computed_permanent` call inside this match would give the whole
        // function a frame. See the helper's doc.
        (
            EventKind::YourSourceDealtNoncombatDamageEqualToToughness,
            GameEvent::DamageDealt { .. },
        ) => lethal_noncombat_from_your_source(state, event, source),
        // Any damage to a player, combat or not (Quest for Pure Flame).
        (EventKind::PlayerDamaged, GameEvent::DamageDealt { to_player: Some(_), .. }) => true,
        (EventKind::LifeGained, GameEvent::LifeGained { .. }) => true,
        (EventKind::CardsExiledFromHandOrByYou, GameEvent::CardsExiledFromHandOrBy { .. }) => true,
        (EventKind::Fights, GameEvent::CreatureFought { .. }) => true,
        (EventKind::DamageToPlayerPrevented, GameEvent::DamagePrevented { to_player: Some(_), .. }) => true,
        (EventKind::ScriedOrSurveiled, GameEvent::ScriedOrSurveiled { .. }) => true,
        (EventKind::Scried, GameEvent::ScriedOrSurveiled { surveil: false, .. }) => true,
        (EventKind::Surveilled, GameEvent::ScriedOrSurveiled { surveil: true, .. }) => true,
        (
            EventKind::OpponentCausedYouToDiscard,
            GameEvent::OpponentCausedYouToDiscard { .. },
        ) => true,
        (EventKind::DungeonCompleted, GameEvent::DungeonCompleted { .. }) => true,
        // Its own trigger is `fire_scheme`'s; this is another scheme that hears of it.
        (EventKind::SetInMotion, GameEvent::SchemeSetInMotion { .. }) => spec.scope != EventScope::SelfSource,
        (EventKind::Proliferated, GameEvent::Proliferated { .. }) => true,
        (EventKind::SagaFinalChapterResolved, GameEvent::SagaFinalChapterResolved { .. }) => true,
        (EventKind::Foraged, GameEvent::Foraged { .. }) => true,
        (EventKind::Performed(act), e) => keyword_act_matches(*act, e),
        (EventKind::EvidenceCollected, GameEvent::EvidenceCollected { .. }) => true,
        (EventKind::GiftGiven, GameEvent::GiftGiven { .. }) => true,
        (EventKind::ClassLevelReached, GameEvent::ClassLevelReached { .. }) => true,
        (EventKind::PlayerCountersAdded, GameEvent::PoisonAdded { .. } | GameEvent::PlayerCountersAdded { .. }) => true,
        (EventKind::RingTempted, GameEvent::RingTempted { .. }) => true,
        // The synthesized twin reaches only "causes you to lose life" listeners;
        // every other `LifeLost` trigger already saw the loss itself.
        (EventKind::LifeLost, GameEvent::LifeLost { .. }) => !spec.self_caused,
        (EventKind::LifeLost, GameEvent::LifeLostToOwnEffect { .. }) => spec.self_caused,
        (EventKind::StepBegins(s), GameEvent::StepChanged(got)) => s == got,
        (EventKind::TurnBegins, GameEvent::TurnStarted { .. }) => true,
        (EventKind::CounterAdded(k), GameEvent::CounterAdded { counter_type, .. }) => counter_type == k,
        (EventKind::CounterRemoved(k), GameEvent::CounterRemoved { counter_type, .. }) => counter_type == k,
        (EventKind::AnyCounterAdded, GameEvent::CounterAdded { counter_type, .. }) => !counter_type.is_designation(),
        (EventKind::AnyCounterAdded, GameEvent::KeywordCounterAdded { .. }) => true,
        (EventKind::AbilityActivated, GameEvent::AbilityActivated { mana, .. }) => !mana,
        (
            EventKind::AbilityActivatedWith(t),
            GameEvent::AbilityActivated { exhaust, sacrificed, paid, adapt, ninjutsu, mana, loyalty, power_up, embalm, treasure, boast, outlast, tap_cost, from_graveyard, .. },
        ) => {
            use crate::effect::ActivationTrait as T;
            match t {
                // A mana activation is seen only by the trait that asks for it.
                T::ManaWithoutTap => *mana,
                _ if *mana => false,
                T::Sacrifice => *sacrificed,
                T::LifePaid => *paid > 0 && !*loyalty,
                T::Exhaust => *exhaust,
                T::Adapt => *adapt,
                T::Ninjutsu => *ninjutsu,
                T::Loyalty => *loyalty,
                T::PowerUp => *power_up,
                T::Embalm => *embalm,
                T::TreasureMana => *treasure,
                T::Boast => *boast,
                T::Outlast => *outlast,
                T::NonManaTap => *tap_cost,
                T::FromGraveyard => *from_graveyard,
            }
        }
        (EventKind::CardLeftGraveyard, GameEvent::CardLeftGraveyard { .. }) => true,
        (EventKind::LandPutIntoGraveyard, GameEvent::CardPutIntoGraveyard { is_land: true, .. }) => true,
        (EventKind::PutIntoGraveyard, GameEvent::CardPutIntoGraveyard { .. }) => true,
        // CR 701.17b — a milled card is "put into a graveyard from a library",
        // so "whenever a card is put into a graveyard from anywhere" triggers
        // (Emrakul self-mill, The Haunt of Hightower) fire on mills too.
        (EventKind::PutIntoGraveyard, GameEvent::CardMilled { .. }) => true,
        (EventKind::PutIntoHandFromGraveyard, GameEvent::CardPutIntoHandFromGraveyard { .. }) => true,
        (EventKind::CardExiled, GameEvent::PermanentExiled { .. }) => true,
        // "When this is put into exile" says from where; a watcher needn't.
        (EventKind::CardExiled, GameEvent::CardExiledFrom { from: 0, .. }) => spec.scope != EventScope::SelfSource,
        (
            EventKind::CardExiledFrom(mask),
            GameEvent::CardExiledFrom { from, .. },
        ) => mask & from != 0,
        (EventKind::BecameTarget, GameEvent::BecameTarget { .. }) => true,
        (EventKind::BecameTarget, GameEvent::PlayerBecameTarget { .. }) => {
            matches!(
                spec.scope,
                EventScope::YouOrYourPermanentTargetedByOpponent | EventScope::YouTargeted | EventScope::ChosenPlayerTargeted
            )
        }
        (EventKind::ChoseTargets, GameEvent::ChoseTargets { .. }) => true,
        (EventKind::CardCycled, GameEvent::CardCycled { .. }) => true,
        (EventKind::CardMilled, GameEvent::CardMilled { .. }) => true,
        (EventKind::CardMilled, GameEvent::CardSurveiledIntoGraveyard { .. }) => true,
        (EventKind::CardMilled, GameEvent::CardRevealedIntoGraveyard { .. }) => true,
        (EventKind::Milled, GameEvent::CardMilled { .. } | GameEvent::CardMilledAway { .. }) => true,
        (
            EventKind::PermanentDestroyedByEffect,
            GameEvent::PermanentDestroyedByEffect { .. },
        ) => true,
        (EventKind::ManifestedDread, GameEvent::ManifestedDread { .. }) => true,
        (EventKind::BecomesUntapped, GameEvent::PermanentUntapped { .. }) => true,
        (EventKind::Tapped, GameEvent::PermanentTapped { .. }) => true,
        (EventKind::PaidLife, GameEvent::PaidLife { .. }) => true,
        (
            EventKind::CrewsOrSaddles { .. },
            GameEvent::VehicleCrewed { .. } | GameEvent::MountSaddled { .. },
        ) => true,
        (EventKind::RoomFullyUnlocked, GameEvent::RoomFullyUnlocked { .. }) => true,
        (EventKind::CommanderPutIntoCommandZone, GameEvent::CommanderPutIntoCommandZone { .. }) => true,
        (EventKind::CaseSolved, GameEvent::CaseSolved { .. }) => true,
        (EventKind::PhasesIn, GameEvent::PermanentPhasedIn { .. }) => true,
        (EventKind::PhasesOut, GameEvent::PermanentPhasedOut { .. }) => true,
        (EventKind::CumulativeUpkeepUnpaid, GameEvent::CumulativeUpkeepUnpaid { .. }) => true,
        // CR 800.4 — the trigger's controller must be the seat that just
        // gained control (Risky Move fires for the new controller only).
        (EventKind::GainedControlOfThis, GameEvent::ControlChanged { card_id, to, .. }) => {
            source.is_none_or(|src| *card_id == src.id && *to == src.controller)
        }
        // CR 800.4 — the losing half. `from != to` is guaranteed by the
        // emitter; `dispatch_triggers_for_events` re-points the trigger's
        // controller at `from`, which is no longer the source's controller.
        (EventKind::LostControl { yours: false }, GameEvent::ControlChanged { card_id, from, to }) => {
            source.is_none_or(|src| *card_id == src.id) && from != to
        }
        (EventKind::LostControl { yours: true }, GameEvent::ControlChanged { card_id, from, to }) => {
            source.is_none_or(|src| *card_id != src.id && *from == src.controller)
                && !state.same_team(*from, *to)
        }
        (EventKind::Explored, GameEvent::Explored { .. }) => true,
        (EventKind::Connived, GameEvent::Connived { .. }) => true,
        (EventKind::DealtExcessDamage { .. }, GameEvent::ExcessNoncombatDamage { .. }) => true,
        (EventKind::DealtExcessDamage { noncombat_only }, GameEvent::ExcessCombatDamage { .. }) => !noncombat_only,
        (EventKind::Discovered, GameEvent::Discovered { .. }) => true,
        (EventKind::BecameMonstrous, GameEvent::BecameMonstrous { .. }) => true,
        (EventKind::Transformed, GameEvent::Transformed { .. }) => true,
        (EventKind::VisitedAttraction, GameEvent::AttractionVisited { .. }) => true,
        (EventKind::Mutated, GameEvent::Mutated { .. }) => true,
        (EventKind::TurnedFaceUp, GameEvent::TurnedFaceUp { .. }) => true,
        (EventKind::TokenCreated, GameEvent::TokenCreated { .. }) => true,
        (
            EventKind::PermanentReturnedToHand,
            GameEvent::PermanentReturnedToHand { .. },
        ) => true,
        (EventKind::SpellCountered, GameEvent::SpellCountered { .. }) => true,
        (EventKind::EnergyGained, GameEvent::EnergyGained { .. }) => true,
        (EventKind::DiscardedOneOrMore, GameEvent::DiscardedBatch { .. }) => true,
        (EventKind::Expend, GameEvent::Expended { .. }) => true,
        (EventKind::CommittedCrime, GameEvent::CommittedCrime { .. }) => true,
        (EventKind::PlayerSearchedLibrary, GameEvent::PlayerSearchedLibrary { .. }) => true,
        (EventKind::LibraryShuffled, GameEvent::LibraryShuffled { .. }) => true,
        (EventKind::TappedForMana, GameEvent::TappedForMana { .. }) => true,
        (EventKind::WonContest { clash: false }, GameEvent::CoinFlipWon { .. }) => true,
        (EventKind::WonContest { clash: true }, GameEvent::ClashWon { .. }) => true,
        (EventKind::VotingFinished, GameEvent::VotingFinished) => true,
        (EventKind::LostCoinFlip, GameEvent::CoinFlipLost { .. }) => true,
        (EventKind::RolledDice, GameEvent::DiceRolled { .. }) => true,
        (EventKind::RolledNaturalMax, GameEvent::RolledNaturalMax { .. }) => true,
        (EventKind::AuraAttached, GameEvent::AuraAttached { .. })
        | (EventKind::AuraAttachedToAny, GameEvent::AuraAttached { .. }) => true,
        (
            EventKind::BecameAttached,
            GameEvent::AttachmentMoved { attached_to: Some(_), .. },
        ) => true,
        (EventKind::DayNightChanged, GameEvent::DayNightChanged { was_transition, .. }) => {
            *was_transition
        }
        _ => false,
    }
}

/// Taii Wakeen — "whenever a source you control deals noncombat damage equal
/// to a creature's toughness" (CR 120, measured against the *computed*
/// toughness at damage time).
///
/// Out of line and `#[cold]` because it's the only `call` in
/// [`event_kind_matches`], and one call in the jump table put a
/// callee-saved-register prologue in the entry block of every
/// `event_matches_spec` call (LLVM doesn't shrink-wrap past the indirect
/// branch). PERF `(-129)`.
#[cold]
#[inline(never)]
fn lethal_noncombat_from_your_source(
    state: &GameState,
    event: &GameEvent,
    source: Option<&CardInstance>,
) -> bool {
    let GameEvent::DamageDealt {
        amount,
        to_card: Some(victim),
        combat: false,
        from_controller: Some(dealer),
        ..
    } = event
    else {
        return false;
    };
    source.is_none_or(|src| {
        *dealer == src.controller
            // Exactly lethal, it has died by the time this is asked: as it last was (CR 608.2h).
            && state
                .computed_permanent(*victim)
                .map(|cp| cp.toughness)
                .or_else(|| state.departed_snapshot(*victim).map(|c| c.toughness()))
                .is_some_and(|t| t > 0 && t as u32 == *amount)
    })
}

/// CR 603.6 — "whenever X happens" kinds fire ONCE PER MATCHING EVENT in a
/// batch (a board wipe's deaths, a draw-three's draws, one effect tapping
/// several). Other kinds (ETB, StepBegins, …) fire at most once per (source,
/// trigger) a batch. One list for the battlefield walk and the graveyard walk
/// of `dispatch_triggers_for_events`, so the two cannot drift.
pub(crate) fn event_kind_fans_out(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Attacks
            | EventKind::Fights
            | EventKind::CreatureDied
            | EventKind::CreatureOrArtifactDied
            | EventKind::PermanentDied
            | EventKind::CreatureSacrificed
            | EventKind::PermanentSacrificed
            | EventKind::PermanentLeavesBattlefield
            // Per creature, like the dies kinds; "one or more" (Dour Port-Mage,
            // Aang) carries `once_per_batch` (Imperial Cosmographer, Syr Vondam).
            | EventKind::CreatureLeavesBattlefieldNotDying
            // The untap step untaps a board at once and one effect taps
            // several; "whenever a permanent becomes untapped / tapped"
            // (Mesmeric Orb, Verity Circle) fires per permanent.
            | EventKind::BecomesUntapped
            | EventKind::Tapped
            | EventKind::CardDrawn
            | EventKind::CardDiscarded
            | EventKind::PutIntoGraveyardFromHand
            // Its twin: Spiritual Focus pays per card an opponent's spell
            // takes, and Mind Rot takes two.
            | EventKind::OpponentCausedYouToDiscard
            | EventKind::CardLeftGraveyard
            | EventKind::CounterAdded(_)
            | EventKind::AnyCounterAdded
            | EventKind::Blocks
            | EventKind::BecomesBlocked
            | EventKind::BlocksNOrMore(_)
            | EventKind::BecomesBlockedByNOrMore(_)
            | EventKind::AttacksAndIsntBlocked
            | EventKind::LifeGained
            | EventKind::LifeLost
            | EventKind::DamageToPlayerPrevented
            | EventKind::EnergyGained
            | EventKind::WonContest { .. }
            | EventKind::LostCoinFlip
            | EventKind::RolledDice
            | EventKind::BecameTarget
            // Enrage fires once per instance of damage (CR 702.130a).
            | EventKind::DealtDamage
            // A Tekuthal-doubled proliferate emits two events in one batch;
            // payoffs fire once per proliferation.
            | EventKind::Proliferated
            // A mill of three is three events, and the singular wording
            // ("whenever **a** land card is put into your graveyard from your
            // library" — Pedantic Learning, Dreadhound) fires per card. The
            // plural "one or more" (Devourer of Memory) pins itself with
            // `once_per_batch`.
            | EventKind::CardMilled
            | EventKind::Milled
            // CR 603.6 — a `CreateToken { count: 3 }`, a mass reanimation or a
            // two-sided ETB pushes several `PermanentEntered` into ONE batch,
            // and the singular wording ("whenever **another creature** you
            // control enters" — Soul Warden) fires per permanent. The plural
            // ("one or more") pins itself with `once_per_batch`. `SelfSource`
            // ETBs never reach here — `is_event_hardcoded` routes them to
            // `fire_self_etb_triggers`.
            | EventKind::EntersBattlefield
            // CR 603.6, the rest of the singular-wording kinds; each was
            // probed against a real batch and fired once where the card wants N:
            //   PutIntoGraveyard      The Haunt of Hightower (five-card mill)
            //   LandPutIntoGraveyard  Slogurk (five milled lands)
            //   TokenCreated          Mirkwood Bats (three tokens)
            //   Explored              Wildgrowth Walker (two explores)
            //   PlayerDamaged         Aurification (two attackers: two
            //                         `DamageDealt{to_player}` in the batch)
            //   CardExiled            Soulherder (two exiles)
            //   LandPlayed            landfall — Gandalf, Shadow's Foe blinking
            //                         two lands; no catalog card prints the
            //                         plural wording
            // The plural "one or more" wordings pin themselves (Moonshadow, The
            // Gitrog Monster, Kambal) or carry `once_per_turn`, which excludes
            // fan-out anyway.
            | EventKind::LandPlayed
            | EventKind::PutIntoGraveyard
            | EventKind::LandPutIntoGraveyard
            | EventKind::TokenCreated
            | EventKind::Explored
            | EventKind::Connived
            | EventKind::PlayerDamaged
            // Its noncombat half: a spell that hits two opponents deals damage
            // "to an opponent" twice (Niv-Mizzet, Visionary; Virtue of Courage).
            | EventKind::PlayerDealtNoncombatDamage
            | EventKind::CardExiled
            // Soulherder and Captain Marvel in a Commander game; Ketramose's "one or more" pins itself.
            | EventKind::CardExiledFrom(_)
            // CR 603.2 — "whenever a permanent is returned to your hand"
            // (Azorius Aethermage, Warped Devotion, Justice, Stormfront
            // Riders) fires per permanent; a two-creature bounce read 1.
            | EventKind::PermanentReturnedToHand
            | EventKind::PutIntoHandFromGraveyard
            // One event per investigation, exploit, enlist or die: "whenever
            // you roll a 4 or higher" off three dice fires per die (Mr. House).
            | EventKind::Performed(_)
            // CR 603.2c — each `DiscardedBatch` is already ONE player's "one
            // or more", so "whenever a player discards one or more cards"
            // fires once per discarding player (Tinybones, Pocket Nuisance —
            // "each opponent discards" read as one trigger).
            | EventKind::DiscardedOneOrMore
            // CR 603.2c — the rest of the singular wordings, a shuffle a seat (Psychogenic Probe under Timetwister), a
            // permanent destroyed (Karmic Justice under Armageddon), a spell countered (Lullmage Mentor, Swift Silence).
            | EventKind::LibraryShuffled
            | EventKind::PermanentDestroyedByEffect
            | EventKind::NthCardDrawnThisTurn(_)
            | EventKind::FirstCardDrawnThisTurn
            | EventKind::PlayerSearchedLibrary
            | EventKind::DealtExcessDamage { .. }
            | EventKind::YourSourceDealtNoncombatDamageEqualToToughness
            | EventKind::Transformed
            | EventKind::TurnedFaceUp
            | EventKind::SpellCountered
            | EventKind::PhasesIn
            | EventKind::LostControl { .. }
    )
}

/// CR 701.15b — ONE card reaching a graveyard can put TWO matching records in
/// one batch: mills through `route_to_graveyard` push `CardPutIntoGraveyard`
/// AND `CardMilled`, both matching `EventKind::PutIntoGraveyard`. "Whenever a
/// card is put into a graveyard" is once per CARD, so a fanned-out trigger
/// on this kind dedupes on the subject. Not fixable at the emission sites:
/// the dredge mill pushes only `CardMilled` and must still fire this kind.
///
/// One list for both walks of `dispatch_triggers_for_events`, like
/// `event_kind_fans_out` (the graveyard walk once missed it: Ichor
/// Wellspring drew two off a one-card mill).
///
/// Exactly this kind: a card reaches a graveyard once per batch, so the
/// dedupe can't swallow a real second fire, whereas other fanned-out kinds
/// can legitimately carry two events for one subject (two damage instances
/// on one creature).
pub(crate) fn fanout_dedupes_on_subject(kind: &EventKind) -> bool {
    matches!(kind, EventKind::PutIntoGraveyard)
}

/// CR 701.15b — one fired trigger per SUBJECT, for the kinds where a single
/// batch can carry more than one record about the same object.
///
/// ⚠ A mill puts both `CardPutIntoGraveyard` and `CardMilled` in the batch
/// for one card (The Haunt of Hightower took 10 counters off a five-card
/// mill). Both trigger walks call this, so there's no second copy to forget
/// (the graveyard walk once lacked it — Ichor Wellspring).
///
/// Returns true when the caller should skip this event: the subject has
/// already minted a trigger in this batch. Non-deduping kinds and
/// subject-less events always return false.
pub(crate) fn subject_already_fired(
    seen: &mut Vec<crate::card::CardId>,
    kind: &EventKind,
    subject: Option<crate::game::effects::EntityRef>,
) -> bool {
    if !fanout_dedupes_on_subject(kind) {
        return false;
    }
    let Some(
        crate::game::effects::EntityRef::Permanent(sid)
        | crate::game::effects::EntityRef::Card(sid),
    ) = subject
    else {
        return false;
    };
    if seen.contains(&sid) {
        return true;
    }
    seen.push(sid);
    false
}

/// The `EventScope::SelfSource` kinds that fire off a card sitting in a
/// **graveyard** at dispatch time, rather than off a permanent on the
/// battlefield.
///
/// Read by two walkers that must agree: the `SelfSource` scope arm below
/// (matching the event's card against the source) and the dispatcher's
/// graveyard walk in `game/mod.rs` (deciding whose abilities are looked at).
/// A kind admitted by only one is a trigger that silently never fires.
pub(crate) fn is_graveyard_self_source_kind(kind: &EventKind) -> bool {
    matches!(
        kind,
        // CR 702.29c — "These abilities trigger from whatever zone the card
        // winds up in after it's cycled."
        EventKind::CardCycled
            // Narcomoeba, Creeping Chill.
            | EventKind::CardMilled
            // Pure Intentions' own half.
            | EventKind::CardDiscarded
            // Sand Golem, Mangara's Blessing.
            | EventKind::OpponentCausedYouToDiscard
            // "When this is put into a graveyard from anywhere" (Emrakul).
            | EventKind::PutIntoGraveyard
            // Karlach, Raging Tiefling's faces.
            | EventKind::Performed(
                crate::effect::KeywordAct::Specialized | crate::effect::KeywordAct::SpecializedFromGraveyard
            )
    )
}

/// Returns true if `event` matches the `EventSpec` on `source` (a permanent
/// on the battlefield). Used by the trigger dispatcher to decide whether a
/// triggered ability should be pushed onto the stack.
///
/// **The kind test is the whole function for most calls and is a leaf**, so
/// it's kept apart from the riders' frame: the dispatcher asks this per
/// (permanent, trigger, event), and most pairs can't match at all (PERF
/// `(-129)`). The riders are `#[inline(never)]` behind an identical
/// signature, so this is a tail call on the rest and a frameless test on
/// the majority.
pub(crate) fn event_matches_spec(
    state: &GameState,
    event: &GameEvent,
    spec: &EventSpec,
    source: &CardInstance,
) -> bool {
    if !event_kind_matches(state, event, spec, Some(source)) {
        return false;
    }
    event_matches_spec_rest(state, event, spec, source)
}

/// [`event_matches_spec`] with the event's variant mask already in hand:
/// the dispatcher derives [`event_kind_bits`] once per event for its batch
/// mask, and the per-pair loop hands it back here instead of re-deriving
/// it per (pair, event) (PERF `(-274)`). `bits` must be `event_kind_bits(event)`.
#[inline]
pub(crate) fn event_matches_spec_with_bits(
    state: &GameState,
    event: &GameEvent,
    bits: u128,
    spec: &EventSpec,
    source: &CardInstance,
) -> bool {
    debug_assert_eq!(bits, event_kind_bits(event));
    if bits & spec.kind.bit() == 0 || !event_payload_matches(state, event, spec, Some(source)) {
        return false;
    }
    event_matches_spec_rest(state, event, spec, source)
}

/// The riders on [`event_matches_spec`], reached only once the kind test has
/// passed. Same arguments in the same order, so the call above is a tail jump.
#[inline(never)]
fn event_matches_spec_rest(
    state: &GameState,
    event: &GameEvent,
    spec: &EventSpec,
    source: &CardInstance,
) -> bool {
    // CR 108.2 / 111.1 — "a card is put into a graveyard" is no token; the
    // token's own "when this is put into a graveyard" is about itself.
    if let GameEvent::CardPutIntoGraveyard { card_id, .. } = event
        && !spec.tokens_too
        && spec.scope != EventScope::SelfSource
        && matches!(spec.kind, EventKind::PutIntoGraveyard | EventKind::LandPutIntoGraveyard)
        && state.find_card_anywhere(*card_id).is_none_or(|c| c.is_token)
    {
        return false;
    }
    // "Whenever a [filter] deals damage …" — the damage events bind the
    // damaged object to `TriggerSource`, so the dealer is gated here.
    if let Some(dealer) = &spec.dealer_filter {
        let GameEvent::DamageDealt { from_card: Some(from), .. } = event else { return false };
        // CR 608.2h — a dealer that has left by now (a resolved burn spell, a
        // creature that died in the same combat) is read as it last existed.
        let gone = state.battlefield_find(*from).is_none();
        let dealer = &*state.as_damage_source(dealer, *from);
        let matched = match gone.then(|| state.leaves_bf_lki.get(from).or_else(|| state.find_card_anywhere(*from))) {
            // The card walker has no source, so "the chosen color" is fixed first.
            Some(Some(last)) => state.evaluate_requirement_on_card(
                &dealer.resolve_chosen_color(source.chosen_color),
                last,
                source.controller,
            ),
            _ => state.evaluate_requirement_static(
                dealer,
                &crate::game::types::Target::Permanent(*from),
                source.controller,
                Some(source.id),
            ),
        };
        if !matched {
            return false;
        }
    }

    // "Whenever [this] becomes the target of a [filter] spell or ability" —
    // the event binds the TARGETED permanent to `TriggerSource`, so the
    // targeting object is gated here (Fugitive Druid's Aura spells).
    if let Some(causer) = &spec.causer_filter {
        let (GameEvent::BecameTarget { by: Some(by), .. } | GameEvent::PlayerBecameTarget { by: Some(by), .. }) = event
        else {
            return false;
        };
        if !state.evaluate_requirement_static(
            causer,
            &crate::game::types::Target::Permanent(*by),
            source.controller,
            Some(source.id),
        ) {
            return false;
        }
    }

    // "…the target of an activated ability" (Professor Hojo): the targeting
    // source has an activated ability on the stack.
    if spec.by_activated_ability {
        let GameEvent::BecameTarget { by: Some(by), .. } = event else { return false };
        if !state.stack.iter().any(|si| {
            matches!(si, crate::game::types::StackItem::Trigger { source, activated: true, .. } if source == by)
        }) {
            return false;
        }
    }

    if spec.by_backup_ability
        && !matches!(event, GameEvent::BecameTarget { target, by: Some(by), .. } if state.backup_from_targets(*by, *target))
    {
        return false;
    }

    // "…causes its controller to shuffle" (Widespread Panic).
    // "…causes you to lose life" (Sahir) rides the synthesized twin, which is
    // self-caused by construction.
    if spec.self_caused
        && !matches!(event, GameEvent::LibraryShuffled { player, cause } if *cause == Some(*player))
        && !matches!(event, GameEvent::LifeLostToOwnEffect { .. })
    {
        return false;
    }

    // "…activates an ability without {T} in its activation cost" (Haunting
    // Wind) — a tap-cost activation is left to the companion tap trigger.
    if spec.exclude_tap_cost_abilities
        && matches!(event, GameEvent::AbilityActivated { tap_cost: true, .. })
    {
        return false;
    }

    // An unearth or a Skeleton's return is no permanent's ability.
    if spec.exclude_graveyard_abilities
        && matches!(event, GameEvent::AbilityActivated { from_graveyard: true, .. })
    {
        return false;
    }

    // "…becomes tapped, if it isn't being declared as an attacker" (Verity
    // Circle) — exclude the CR 508.1f attacker tap.
    if spec.exclude_attacker_taps
        && matches!(event, GameEvent::PermanentTapped { as_attacker: true, .. })
    {
        return false;
    }

    // CR 702.122e — outside `SelfSource` (a crew member's own "crews a
    // Vehicle"), a crew / saddle trigger is the Vehicle's "becomes crewed":
    // it hears the resolution, not the payment.
    if matches!(spec.kind, EventKind::CrewsOrSaddles { .. })
        && spec.scope != EventScope::SelfSource
        && matches!(
            event,
            GameEvent::VehicleCrewed { resolved: false, .. } | GameEvent::MountSaddled { resolved: false, .. }
        )
    {
        return false;
    }

    // CR 702.122/702.171 — a "during your main phase" crew/saddle trigger:
    // the controller must be the active player in a main phase.
    if matches!(spec.kind, EventKind::CrewsOrSaddles { main_phase_only: true })
        && !(state.on_active_team(source.controller) && state.step.is_main_phase())
    {
        return false;
    }

    // CR 303.4 — "Whenever an Aura you control becomes attached to a creature
    // you control" (Siona). The YourControl scope below gates on the Aura's
    // controller; here we additionally require the attached-to permanent to be
    // a creature the trigger's controller controls.
    if let (EventKind::AuraAttached, GameEvent::AuraAttached { attached_to, .. }) =
        (&spec.kind, event)
    {
        let host_ok = state.battlefield_find(*attached_to).is_some_and(|c| {
            c.controller == source.controller && state.computed_is_creature(c)
        });
        if !host_ok {
            return false;
        }
    }

    // BecameTarget has an implicit "the trigger source is the targeted
    // permanent" check — the trigger fires for the targeted permanent
    // by design (CR 603.x — "this permanent becomes the target …"
    // triggers always reference the source as the target). The scope
    // check below then refines on the caster.
    if let (EventKind::BecameTarget, GameEvent::BecameTarget { target, .. }) =
        (&spec.kind, event)
        && *target != source.id
        // The "any permanent you control" scope intentionally fires for
        // subjects other than the source, so skip the implicit check there.
        // `AnyPlayer` is the global "whenever a creature becomes the target
        // of a spell or ability" rail (Horobi, Death's Wail) — it fires for
        // any creature targeted, with the `with_filter` predicate refining.
        && spec.scope != EventScope::YourPermanentTargetedByOpponent
        && spec.scope != EventScope::YouOrYourPermanentTargetedByOpponent
        && spec.scope != EventScope::YouTargeted
        && spec.scope != EventScope::ChosenPlayerTargeted
        && spec.scope != EventScope::YourCreatureOrCreatureSpellTargetedByOpponent
        && spec.scope != EventScope::YourCreatureTargeted
        && spec.scope != EventScope::OpponentCreatureTargetedByYou
        && spec.scope != EventScope::PlayerOrPermanentTargetedByYourAbility
        && spec.scope != EventScope::AnyPlayer
        // "When enchanted creature becomes the target": the subject is the
        // Aura's host, matched by the scope arm below.
        && spec.scope != EventScope::EnchantedBySource
    {
        return false;
    }

    let scope_ok = match spec.scope {
        EventScope::SelfSource => matches!(
            event,
            GameEvent::PermanentEntered { card_id } if *card_id == source.id
        ) || matches!(
            event,
            GameEvent::AttackerDeclared(id) if *id == source.id
        ) || matches!(
            event,
            GameEvent::CreatureDied { card_id } if *card_id == source.id
        ) || matches!(
            // CR 603.10a — "when this is put into a graveyard from the
            // battlefield", read off the death snapshot: only a static-granted
            // copy reaches here (the death path collects the printed one).
            event,
            GameEvent::PermanentDied { card_id, .. } if *card_id == source.id
        ) || matches!(
            event,
            GameEvent::CreatureSacrificed { card_id, .. } if *card_id == source.id
        ) || matches!(
            event,
            GameEvent::PermanentSacrificed { card_id, .. } if *card_id == source.id
        ) || matches!(
            // "When this is put into exile from the battlefield" — fires from
            // LKI off the exiled card itself (God-Eternal Kefnet/Bontu recur).
            event,
            GameEvent::PermanentExiled { card_id } if *card_id == source.id
        ) || matches!(
            // The origin-scoped twin (Market Gnome's craft-cost exile).
            event,
            GameEvent::CardExiledFrom { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 718.5 — the visit ability belongs to the Attraction that was
            // visited, so only that object's trigger fires.
            event,
            GameEvent::AttractionVisited { card_id }
            | GameEvent::Acted { act: crate::effect::KeywordAct::CrankedContraption, card_id, .. }
                if *card_id == source.id
        ) || (
            // `Blocks` is the blocker side (source must equal `blocker`),
            // `BecomesBlocked` the attacker side (source must equal
            // `attacker`) of the same `BlockerDeclared` event.
            matches!(event, GameEvent::BlockerDeclared { blocker, .. }
                if matches!(spec.kind, EventKind::Blocks | EventKind::BlocksNOrMore(_))
                    && *blocker == source.id)
            || matches!(event, GameEvent::BlockerDeclared { attacker, .. }
                if matches!(spec.kind, EventKind::BecomesBlocked
                    | EventKind::BecomesBlockedByNOrMore(_))
                    && *attacker == source.id)
            || matches!(event, GameEvent::AttackerWentUnblocked { attacker }
                if matches!(spec.kind, EventKind::AttacksAndIsntBlocked) && *attacker == source.id)
            || matches!(event, GameEvent::BecameBlocked { attacker } if *attacker == source.id)
        ) || matches!(
            event,
            GameEvent::CounterAdded { card_id, .. } | GameEvent::KeywordCounterAdded { card_id, .. }
                if *card_id == source.id
        ) || matches!(
            event,
            GameEvent::CounterRemoved { card_id, .. } if *card_id == source.id
        ) || matches!(
            // Enrage: "Whenever this creature is dealt damage." Source
            // must equal the damaged card.
            event,
            GameEvent::DamageDealt { to_card: Some(cid), .. } if *cid == source.id
        ) || matches!(
            // "Whenever this creature deals damage to a player" (Shocker,
            // Thalakos Dreamsower) — the source is the *dealer* here, not the
            // damaged object.
            event,
            GameEvent::DamageDealt { to_player: Some(_), from_card: Some(f), .. }
                if matches!(spec.kind, EventKind::PlayerDamaged) && *f == source.id
        ) || (
            // The graveyard-resident family (CR 702.29c and siblings): the
            // card is already in a graveyard at dispatch, so `SelfSource`
            // identifies it by id and the dispatcher's graveyard walk finds
            // its abilities.
            // ⚠ One list, two walkers: `is_graveyard_self_source_kind` is
            // read here and by that walk in `game/mod.rs`; a kind admitted by
            // only one is a silently dead trigger (as `CardDiscarded` /
            // `OpponentCausedYouToDiscard` were: Pure Intentions, Sand Golem).
            is_graveyard_self_source_kind(&spec.kind)
                && matches!(
                    event,
                    GameEvent::CardCycled { card_id, .. }
                    | GameEvent::CardMilled { card_id, .. }
        | GameEvent::CardMilledAway { card_id, .. }
                    | GameEvent::CardSurveiledIntoGraveyard { card_id, .. }
                    | GameEvent::CardRevealedIntoGraveyard { card_id, .. }
                    | GameEvent::CardDiscarded { card_id, .. }
                    | GameEvent::OpponentCausedYouToDiscard { card_id, .. }
                    | GameEvent::CardPutIntoGraveyard { card_id, .. }
                        if *card_id == source.id
                )
        ) || matches!(
            // "When this card is put into your hand from your graveyard" —
            // fires from the hand off the card itself (Golgari Brownscale).
            event,
            GameEvent::CardPutIntoHandFromGraveyard { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 717.2 — "When this Class becomes level N" fires off the
            // Class itself; the specific level is checked by the trigger's
            // `Predicate::SourceClassLevelIs(N)` filter.
            event,
            GameEvent::ClassLevelReached { source: cid, .. } if *cid == source.id
        ) || matches!(
            // CR 702.108 Inspired — "Whenever this becomes untapped."
            event,
            GameEvent::PermanentUntapped { card_id } if *card_id == source.id
        ) || matches!(
            // "Whenever this creature becomes tapped" (Vampire Envoy).
            event,
            GameEvent::PermanentTapped { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 605 — "Whenever you tap this land for mana" (Forbidden
            // Orchard). Source must equal the tapped source.
            event,
            GameEvent::TappedForMana { card_id, .. } if *card_id == source.id
        ) || matches!(
            // "Whenever this Equipment becomes attached" (Blade of Shared
            // Souls). Source must equal the moved attachment.
            event,
            GameEvent::AttachmentMoved { attachment, attached_to: Some(_) }
                if *attachment == source.id
        ) || matches!(
            // CR 303.4 — "Whenever an Aura becomes attached to this creature"
            // (Bramble Elemental). Source must equal the enchanted permanent.
            event,
            GameEvent::AuraAttached { attached_to, .. } if *attached_to == source.id
        ) || matches!(
            // CR 702.26 — "When this phases in." Source must equal the
            // phasing-in permanent.
            event,
            GameEvent::PermanentPhasedIn { card_id }
            | GameEvent::PermanentPhasedOut { card_id }
            | GameEvent::CumulativeUpkeepUnpaid { card_id, .. }
            | GameEvent::CumulativeUpkeepPaid { card_id, .. }
            | GameEvent::EchoPaid { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 701.44 — "Whenever this creature explores." Source must
            // equal the exploring permanent.
            event,
            GameEvent::Explored { card_id, .. } | GameEvent::Connived { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 701.37 — "When this becomes monstrous." Source must equal
            // the permanent that became monstrous.
            event,
            GameEvent::BecameMonstrous { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 712 — "When this transforms." Source must equal the
            // permanent that transformed.
            event,
            GameEvent::Transformed { card_id } if *card_id == source.id
        ) || matches!(
            // CR 702.140f — "Whenever this creature mutates." Source (any card
            // in the merged pile) is the merged host.
            event,
            GameEvent::Mutated { card_id } if *card_id == source.id
        ) || matches!(
            // "When this [specializes / enlists / exploits / becomes renowned]."
            event,
            GameEvent::Specialized { card_id, .. }
                | GameEvent::Enlisted { card_id, .. }
                | GameEvent::Exploited { card_id, .. }
                | GameEvent::BecameRenowned { card_id, .. }
                if *card_id == source.id
        ) || matches!(
            // CR 708.8 — "When this is turned face up." Source must equal
            // the flipped permanent.
            event,
            GameEvent::TurnedFaceUp { card_id } if *card_id == source.id
        ) || matches!(
            // "When this becomes the target of a spell or ability." The
            // implicit target==source.id check above already constrained it;
            // accept the event here so the SelfSource trigger fires (Goldspan
            // Dragon's Treasure, Phantasmal Image's sacrifice rider).
            event,
            GameEvent::BecameTarget { target, .. } if *target == source.id
        ) || matches!(
            // "Whenever this creature leaves the battlefield without dying"
            // (Three Tree Scribe's self half). The source is gone by dispatch,
            // so this matches by id from the event's snapshot.
            event,
            GameEvent::CreatureLeftWithoutDying { card_id, .. } if *card_id == source.id
        ) || matches!(
            // "When this leaves the battlefield" off a bounce / exile: the
            // source is the just-left snapshot the dispatcher's LKI walk hands
            // in (a death is collected before removal instead).
            event,
            GameEvent::PermanentLeftBattlefield { card_id, replaced_death: false, .. } if *card_id == source.id
        ) || matches!(
            // CR 702.122b / 702.171c — "Whenever this creature crews a
            // Vehicle or saddles a Mount": it was tapped to pay the cost.
            event,
            GameEvent::VehicleCrewed { crew, resolved: false, .. } if crew.contains(&source.id)
        ) || matches!(
            event,
            GameEvent::MountSaddled { riders, resolved: false, .. } if riders.contains(&source.id)
        ) || matches!(
            // CR 702.122e — "whenever this Vehicle becomes crewed / this
            // becomes saddled": its ability resolved (Stubborn Burrowfiend).
            event,
            GameEvent::VehicleCrewed { vehicle: id, resolved: true, .. }
                | GameEvent::MountSaddled { mount: id, resolved: true, .. } if *id == source.id
        ) || matches!(
            // CR 800.4 — "when you gain control of this permanent" (Risky
            // Move). The kind arm above already pinned the new controller.
            event,
            GameEvent::ControlChanged { card_id, .. } if *card_id == source.id
        ) || matches!(
            // CR 701.19 — "Whenever this creature regenerates."
            event,
            GameEvent::Regenerated { card_id } if *card_id == source.id
        ) || matches!(
            // "Whenever this permanent activates an ability" — the equipped
            // creature's own activations (Illusionist's Bracers, CR 707.10).
            event,
            GameEvent::AbilityActivated { source: cid, mana: false, .. } if *cid == source.id
        ),
        // CR 810.5 / 810.9 — "you" is one player, not a team: life
        // gained by a teammate doesn't trigger your "whenever you gain
        // life" (Ajani's Pridemate / Sanguine Bond rulings, 2024), and a
        // teammate's creature isn't one you control. "Opponent" is the
        // other team, so teammate actions aren't opponent actions.
        EventScope::YourControl => actor_for_scope(state, event, &spec.kind)
            .is_some_and(|p| p == source.controller),
        EventScope::OpponentControl => actor_for_scope(state, event, &spec.kind)
            .is_some_and(|p| !state.same_team(p, source.controller)),
        EventScope::AnyPlayer | EventScope::ActivePlayer => true,
        EventScope::AnotherOfYours => {
            // "Another creature/permanent you control" ETB / die / attack
            // triggers check (1) the subject isn't the source itself, and (2)
            // the subject's controller (graveyard owner for a CreatureDied
            // subject) is the source's controller — else they fire for
            // opponents' subjects too (Felisa, Sparring Regimen).
            let Some(target) = event_card(event) else { return false; };
            if target == source.id { return false; }
            let died = matches!(event, GameEvent::CreatureDied { .. } | GameEvent::PermanentDied { .. });
            // CR 701.21a — a sacrifice is by whoever controlled it, whoever's graveyard it is in.
            let sacrificed = match event {
                GameEvent::CreatureSacrificed { who, .. } | GameEvent::PermanentSacrificed { who, .. } => Some(*who),
                _ => None,
            };
            let subject_controller = sacrificed
                .or_else(|| state.battlefield_find(target).map(|c| c.controller))
                // CR 603.10a — a death is read as it last was: a stolen creature
                // was its thief's, whoever's graveyard it is in.
                .or_else(|| {
                    state.died_card_snapshots.get(&target).filter(|_| died).map(|c| c.controller)
                })
                .or_else(|| {
                    state.players.iter().position(|p|
                        p.graveyard.iter().any(|c| c.id == target))
                })
                // A dying token ceases to exist (CR 111.7) in the same SBA sweep
                // that emits its death, so it's nowhere by dispatch;
                // `died_card_snapshots` (filled at die-time in
                // `check_state_based_actions`) lets AnotherOfYours triggers
                // (Witherbloom Pestmaster, Felisa) still fire on token death.
                .or_else(|| state.died_card_snapshots.get(&target).map(|c| c.controller))
                // A creature that left without dying is gone from every zone;
                // its last controller rides the event (Dour Port-Mage).
                .or(match event {
                    GameEvent::CreatureLeftWithoutDying { controller, .. }
                    | GameEvent::PermanentLeftBattlefield { controller, .. } => Some(*controller),
                    // The dead permanent's authoritative last controller (a
                    // stolen permanent that dies fires the thief's watcher).
                    GameEvent::PermanentDied { controller, .. } => Some(*controller),
                    _ => None,
                });
            subject_controller == Some(source.controller)
        }
        // The card sits in a graveyard (the walk already pins it to its
        // owner's); the event must still be "yours". Player-actor events
        // carry the seat; object events (Blood Speaker's entering
        // permanent) fall back to the subject's controller. A spec that
        // demands an opponent actor (Punishing Fire) wants the opposite
        // side, so defer entirely to the `actor_is_opponent` rider below.
        EventScope::FromYourGraveyardAnyPlayer => true,
        EventScope::FromYourGraveyardSourceDamagedOpponent => matches!(
            event,
            GameEvent::DamageDealt { to_player, from_controller: Some(fc), .. }
                // No player damaged: a permanent, which only a `DealtDamage`
                // spec reads (Bloodfeather Phoenix's battle).
                if *fc == source.owner && to_player.is_none_or(|p| !state.same_team(p, source.owner))
        ),
        EventScope::FromYourGraveyard => {
            spec.actor_is_opponent
                || event_actor(state, event)
                    .or_else(|| {
                        event_card(event)
                            .and_then(|cid| state.battlefield_find(cid))
                            .map(|c| c.controller)
                    })
                    .is_some_and(|p| p == source.owner)
        }
        EventScope::YourSourceDamagedOpponent => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), .. }
                if *fc == source.controller
                    && !state.same_team(*p, source.controller)
        ),
        EventScope::YourCreatureCombatDamagedOpponent => {
            your_creature_combat_damaged_opponent(state, event, source.controller)
        }
        EventScope::YourSourceDamagedAnyPlayer => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(_), from_controller: Some(fc), .. }
                if *fc == source.controller
        ),
        EventScope::OpponentSourceDamagedYou => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), .. }
                if *p == source.controller && !state.same_team(*fc, source.controller)
        ),
        EventScope::SourceDamagedYou => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), .. } if *p == source.controller
        ),
        EventScope::YourSourceDamagedYou => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), .. }
                if *p == source.controller && *fc == source.controller
        ),
        EventScope::OpponentSourceDamagedYourPermanent => match event {
            GameEvent::DamageDealt { to_card: Some(c), from_controller: Some(fc), .. } => {
                !state.same_team(*fc, source.controller)
                    && state
                        .battlefield_find(*c)
                        .map(|p| p.controller)
                        .or_else(|| state.died_card_snapshots.get(c).map(|p| p.controller))
                        == Some(source.controller)
            }
            _ => false,
        },
        EventScope::YourOtherSourceDamagedOpponent => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), from_card, .. }
                if *fc == source.controller
                    && !state.same_team(*p, source.controller)
                    && *from_card != Some(source.id)
        ),
        EventScope::YouTargeted => {
            matches!(event, GameEvent::PlayerBecameTarget { player, .. } if *player == source.controller)
        }
        EventScope::ChosenPlayerTargeted => {
            matches!(event, GameEvent::PlayerBecameTarget { player, .. } if Some(*player) == source.chosen_player)
        }
        EventScope::YouOrYourPermanentTargetedByOpponent => match event {
            GameEvent::BecameTarget { target, caster, .. } => {
                state.battlefield_find(*target).is_some_and(|c| c.controller == source.controller)
                    && !state.same_team(*caster, source.controller)
            }
            GameEvent::PlayerBecameTarget { player, caster, .. } => {
                *player == source.controller && !state.same_team(*caster, source.controller)
            }
            _ => false,
        },
        EventScope::YourPermanentTargetedByOpponent => {
            // The targeted permanent must be controlled by the trigger's
            // controller, and the caster must be an opponent. Battle Mammoth.
            if let GameEvent::BecameTarget { target, caster, .. } = event {
                let target_ctrl = state.battlefield_find(*target).map(|c| c.controller);
                target_ctrl == Some(source.controller)
                    && !state.same_team(*caster, source.controller)
            } else {
                false
            }
        }
        EventScope::YourCreatureOrCreatureSpellTargetedByOpponent => {
            // CR 115.1 — a spell on the stack is targeted by its card's id.
            if let GameEvent::BecameTarget { target, caster, .. } = event {
                !state.same_team(*caster, source.controller)
                    && match state.battlefield_find(*target) {
                        Some(c) => c.controller == source.controller && state.computed_is_creature(c),
                        // A spell has no battlefield layers: its card's types.
                        None => state.stack.iter().any(|si| {
                            matches!(si, crate::game::types::StackItem::Spell { card, caster, .. }
                                if card.id == *target
                                    && *caster == source.controller
                                    && card.definition.card_types.contains(&crate::card::CardType::Creature))
                        }),
                    }
            } else {
                false
            }
        }
        EventScope::YourCreatureTargeted => {
            // Any caster; the targeted permanent must be a creature the
            // trigger's controller controls (Nadu).
            if let GameEvent::BecameTarget { target, .. } = event {
                state
                    .battlefield_find(*target)
                    // A creature now — a crewed Vehicle counts (Nadu).
                    .is_some_and(|c| {
                        c.controller == source.controller && state.computed_is_creature(c)
                    })
            } else {
                false
            }
        }
        EventScope::PlayerOrPermanentTargetedByYourAbility => {
            // A spell targets as the card on the stack (`by`); anything else
            // declaring targets is an ability (activated or triggered).
            let by_ability = |by: &Option<CardId>| {
                !by.is_some_and(|b| {
                    state.stack.iter().any(|si| {
                        matches!(si, crate::game::types::StackItem::Spell { card, .. } if card.id == b)
                    })
                })
            };
            match event {
                GameEvent::BecameTarget { target, caster, by } => {
                    *caster == source.controller && by_ability(by) && state.battlefield_find(*target).is_some()
                }
                GameEvent::PlayerBecameTarget { caster, by, .. } => *caster == source.controller && by_ability(by),
                _ => false,
            }
        }
        EventScope::OpponentCreatureTargetedByYou => {
            // You chose the target; the creature is an opponent's (Willbreaker).
            if let GameEvent::BecameTarget { target, caster, .. } = event {
                *caster == source.controller
                    && state.battlefield_find(*target).is_some_and(|c| {
                        !state.same_team(c.controller, source.controller) && state.computed_is_creature(c)
                    })
            } else {
                false
            }
        }
        EventScope::OpponentAttackerUnblockedAttackingYou => match event {
            GameEvent::AttackerWentUnblocked { attacker } | GameEvent::BecameBlocked { attacker } => {
                state.attacking.iter().any(|a| {
                    a.attacker == *attacker
                        && a.target == crate::game::types::AttackTarget::Player(source.controller)
                }) && state
                    .battlefield_find(*attacker)
                    .is_some_and(|c| !state.same_team(c.controller, source.controller))
            }
            _ => false,
        },
        // Dispatched manually in `declare_attackers` (the defending player's
        // listeners get the attacker's controller bound into the target
        // slot), so the unified dispatcher must not also fire it.
        EventScope::ControllerAttackedByOpponent
        | EventScope::ControllerPlaneswalkerAttackedByOpponent
        | EventScope::ControllerAttackedDirectlyByOpponent
        | EventScope::OpponentOfYoursAttacked
        | EventScope::AnyPlayerAttacks
        | EventScope::YouAttackedPlayer => false,
        // "When enchanted creature dies / is dealt damage" — the subject must
        // be enchanted by this source Aura. Deaths read the death-time snapshot
        // (`auras_at_death`, since the host has already left); other events read
        // the Aura's live `attached_to` host on the battlefield.
        EventScope::EnchantedBySource => match event {
            // Death or exile of the enchanted host both consult the
            // leaves-battlefield snapshot (`auras_at_death`), since the host is
            // already gone by dispatch time (Minion's Return, Kaya's Ghostform).
            GameEvent::CreatureDied { card_id }
            | GameEvent::PermanentDied { card_id, .. }
            | GameEvent::PermanentExiled { card_id } => state
                .auras_at_death
                .get(card_id)
                .is_some_and(|auras| auras.iter().any(|(a, _)| *a == source.id)),
            // "When enchanted creature leaves the battlefield" (Traveling
            // Plague) on a non-death leave: the Aura is still attached at
            // dispatch time (the SBA that orphans it runs after), with the
            // snapshot as the fallback. Unmatched until 2026-09-10.
            GameEvent::PermanentLeftBattlefield { card_id: cid, .. } => state
                .battlefield_find(source.id)
                .and_then(|a| a.attached_to)
                .is_some_and(|host| host == *cid)
                || state
                    .auras_at_death
                    .get(cid)
                    .is_some_and(|auras| auras.iter().any(|(a, _)| *a == source.id)),
            // CR 603.2 — the trigger condition is checked when the damage is
            // dealt, before the lethal-damage SBA. When the host died to that
            // same damage the Aura is already orphaned, so fall back to the
            // death snapshot (Soul Link's "is dealt damage" half).
            GameEvent::DamageDealt { to_card: Some(cid), .. } => state
                .battlefield_find(source.id)
                .and_then(|a| a.attached_to)
                .is_some_and(|host| host == *cid)
                || state
                    .auras_at_death
                    .get(cid)
                    .is_some_and(|auras| auras.iter().any(|(a, _)| *a == source.id)),
            // "Whenever enchanted creature attacks" (the Theros Ordeals) —
            // the host is still on the battlefield, so read `attached_to`.
            // "When enchanted creature is turned face up" (Fatal Mutation).
            // "Whenever you activate a loyalty ability of enchanted
            // planeswalker" (Elspeth's Talent) — the host is the activator.
            // "Whenever enchanted creature attacks and isn't blocked" (Farrel's
            // Mantle; unmatched until 2026-11-28, so it never fired).
            GameEvent::AttackerDeclared(cid)
            | GameEvent::AttackerWentUnblocked { attacker: cid }
            | GameEvent::BecameBlocked { attacker: cid }
            | GameEvent::TurnedFaceUp { card_id: cid }
            | GameEvent::PermanentTapped { card_id: cid, .. }
            | GameEvent::AbilityActivated { source: cid, .. } => {
                state
                    .battlefield_find(source.id)
                    .and_then(|a| a.attached_to)
                    .is_some_and(|host| host == *cid)
            }
            // "Whenever enchanted creature becomes blocked" / "blocks": the
            // `EventKind` says which side of the block is the host.
            GameEvent::BlockerDeclared { blocker, attacker } => {
                let subject = match spec.kind {
                    EventKind::BecomesBlocked | EventKind::BecomesBlockedByNOrMore(_) => attacker,
                    _ => blocker,
                };
                state.battlefield_find(source.id).and_then(|a| a.attached_to) == Some(*subject)
            }
            // CR 303.4a — "whenever enchanted PLAYER …" (Psychic Possession,
            // the Curse cycle). Player-anchored Auras match on the seat.
            GameEvent::CardDrawn { player, .. } => state
                .battlefield_find(source.id)
                .and_then(|a| a.attached_to_player)
                .is_some_and(|seat| seat == *player),
            // "When enchanted creature becomes the target of a spell or
            // ability" (Sleeping Potion, Spinal Graft, Fractured Loyalty) —
            // the host is still on the battlefield. Unmatched until
            // 2026-09-10: the three shipped with a trigger that never fired.
            GameEvent::BecameTarget { target, .. } => state
                .battlefield_find(source.id)
                .and_then(|a| a.attached_to)
                .is_some_and(|host| host == *target),
            _ => false,
        },
        // "Whenever you tap …" — the tap must have been performed by an effect
        // this trigger's controller controls. The subject (tapped permanent) is
        // gated by the trigger's `.with_filter` (typically an opponent's creature).
        EventScope::YouTapped => matches!(
            event,
            GameEvent::PermanentTapped { actor: Some(a), .. } if *a == source.controller
        ),
        EventScope::YouPutCounters => counter_placer(state, event).is_some_and(|p| p == source.controller),
        EventScope::OpponentPutsCountersOnTheirOwn => opponent_put_counters_on_their_own(state, event, source.controller),
    };

    if !scope_ok {
        return false;
    }

    // Actor-is-opponent rider (Opaline Sliver's "a spell an opponent
    // controls" on a SelfSource targeted trigger).
    if spec.actor_is_opponent
        && event_actor(state, event).is_none_or(|p| state.same_team(p, source.controller))
    {
        return false;
    }

    // Filter predicate evaluation is deferred to when the trigger actually
    // resolves; at this stage we just ensure the shape matches.
    true
}

/// The event's actor for `YourControl`/`OpponentControl` scope, disambiguating
/// the two sides of a `BlockerDeclared` event by the trigger's kind: a
/// `BecomesBlocked` observer watches the *attacker*'s controller ("a creature
/// you control becomes blocked" — Tattered Ratter), while `Blocks` watches the
/// *blocker*'s. Every other event falls back to [`event_actor`].
pub(crate) fn actor_for_scope(
    state: &GameState,
    event: &GameEvent,
    kind: &EventKind,
) -> Option<usize> {
    if let GameEvent::BlockerDeclared { blocker, attacker } = event {
        let cid = if matches!(kind, EventKind::BecomesBlocked | EventKind::BecomesBlockedByNOrMore(_))
        {
            *attacker
        } else {
            *blocker
        };
        return state.battlefield_find(cid).map(|c| c.controller);
    }
    // "Whenever a creature you control is dealt damage" scopes on the damaged
    // permanent's controller, not the dealer's (`event_actor`).
    if let GameEvent::DamageDealt { to_card: Some(_), .. } = event {
        return recipient_actor(state, event);
    }
    event_actor(state, event)
}

/// [`EventScope::OpponentPutsCountersOnTheirOwn`]: the placer is an opponent
/// of `controller` and controls the permanent that got the counters.
fn opponent_put_counters_on_their_own(state: &GameState, event: &GameEvent, controller: usize) -> bool {
    let (GameEvent::CounterAdded { card_id, .. } | GameEvent::KeywordCounterAdded { card_id, .. }) = event else {
        return false;
    };
    counter_placer(state, event).is_some_and(|p| {
        !state.same_team(p, controller) && state.battlefield_find(*card_id).is_some_and(|c| c.controller == p)
    })
}

/// Who put a `CounterAdded`'s counters (CR 122.6): its recorded placer, else
/// the permanent's controller — CR 122.6a's default for a permanent entering
/// with counters, and every counter placed outside a resolution.
pub(crate) fn counter_placer(state: &GameState, event: &GameEvent) -> Option<usize> {
    match event {
        GameEvent::CounterAdded { placer: Some(p), .. } | GameEvent::KeywordCounterAdded { placer: Some(p), .. } => {
            Some(*p)
        }
        GameEvent::PoisonAdded { placer, .. } | GameEvent::PlayerCountersAdded { placer, .. } => *placer,
        GameEvent::CounterAdded { card_id, placer: None, .. }
        | GameEvent::KeywordCounterAdded { card_id, placer: None, .. } => {
            state.battlefield_find(*card_id).map(|c| c.controller)
        }
        _ => None,
    }
}

/// The seat a trigger's "that player" names: the event's actor, but for "when a
/// spell or ability an opponent controls causes you to discard this card, that
/// player …" (Psychic Purge) or "destroys a noncreature permanent you control"
/// (Karmic Justice) the seat that did it; the event itself stays the victim's
/// for the "you" and "an opponent" watchers.
pub(crate) fn trigger_that_player(state: &GameState, event: &GameEvent) -> Option<usize> {
    match event {
        GameEvent::OpponentCausedYouToDiscard { by, .. } => Some(*by),
        GameEvent::PermanentDestroyedByEffect { destroyer, .. } => Some(*destroyer),
        _ => event_actor(state, event),
    }
}

/// The "actor" of an event for `EventScope::YourControl` / `OpponentControl`
/// checks: the event's `player` for player-keyed events (CardDrawn,
/// LifeGained, …), else the permanent's controller on the battlefield
/// (PermanentEntered, AttackerDeclared). CreatureDied fires after the card
/// left, so it falls back to the graveyard owner.
pub(crate) fn event_actor(state: &GameState, event: &GameEvent) -> Option<usize> {
    if let Some(p) = event_player(event) {
        return Some(p);
    }
    // CR 602.2 — whoever activated it, a permanent "any player may activate" included.
    if let GameEvent::AbilityActivated { player: Some(p), .. } = event {
        return Some(*p);
    }
    // CR 602.1 — an ability whose cost exiled its own card from a graveyard
    // (embalm, eternalize, scavenge, encore) was activated by that card's
    // owner, the only player who could (Vizier of the Anointed); one whose
    // card waits in a hand or command zone (ninjutsu, CR 702.49) by that seat.
    if let GameEvent::AbilityActivated { source, .. } = event
        && state.battlefield_find(*source).is_none()
    {
        if let Some(c) = state.exile.iter().find(|c| c.id == *source) {
            return Some(c.owner);
        }
        if let Some(p) = state.players.iter().position(|pl| {
            pl.hand.iter().any(|c| c.id == *source) || pl.command.iter().any(|c| c.id == *source)
        }) {
            return Some(p);
        }
    }
    // Damage to a permanent was *caused* by its source's controller — the
    // trigger player of "that source's controller" (Elesh Norn). Scope
    // matching still keys on the damaged permanent (`actor_for_scope`).
    if let GameEvent::DamageDealt { to_card: Some(_), from_controller: Some(fc), .. } = event {
        return Some(*fc);
    }
    recipient_actor(state, event)
}

/// `event_actor`'s card-keyed fallback: the controller of the event's card,
/// on the battlefield or as it last was.
fn recipient_actor(state: &GameState, event: &GameEvent) -> Option<usize> {
    let cid = event_card(event)?;
    if let Some(c) = state.battlefield_find(cid) {
        return Some(c.controller);
    }
    // CR 603.10 — a death event's actor is the creature's *last
    // controller*, not its owner (a stolen creature that dies fires the
    // thief's watcher). The die-snapshot cache holds that (and is the
    // only source for token deaths), so prefer it over the owner walk.
    state
        .died_card_snapshots
        .get(&cid)
        .map(|c| c.controller)
        .or_else(|| {
            state
                .players
                .iter()
                .position(|p| p.graveyard.iter().any(|c| c.id == cid))
        })
}

fn event_player(event: &GameEvent) -> Option<usize> {
    match event {
        GameEvent::DamagePrevented { to_player: Some(player), .. }
        | GameEvent::CardDrawn { player, .. }
        | GameEvent::FirstCardDrawnThisTurn { player, .. }
        | GameEvent::NthCardDrawnThisTurn { player, .. }
        | GameEvent::CardDiscarded { player, .. }
        | GameEvent::CardPutIntoGraveyardFromHand { player, .. }
        | GameEvent::DiscardedBatch { player, .. }
        | GameEvent::LandPlayed { player, .. }
        | GameEvent::SpellCast { player, .. }
        | GameEvent::LifeGained { player, .. }
        | GameEvent::SpellCausedLifeGain { player, .. }
        | GameEvent::EchoPaid { controller: player, .. }
        | GameEvent::CumulativeUpkeepPaid { controller: player, .. }
        | GameEvent::StickerPlaced { player, .. }
        | GameEvent::DidAtRandom { player }
        | GameEvent::Clashed { player, .. }
        | GameEvent::FacedDilemma { player }
        | GameEvent::AttractionOpened { player, .. }
        | GameEvent::PrizeClaimed { player, .. }
        | GameEvent::Acted { player, .. }
        | GameEvent::Sought { player, .. }
        | GameEvent::Conjured { player, .. }
        | GameEvent::CardsPutIntoLibrary { player, .. }
        | GameEvent::TappedForTeamwork { controller: player, .. }
        | GameEvent::ScryPerformed { player, .. }
        | GameEvent::CardsExiledFromHandOrBy { player, .. }
        | GameEvent::CardExiledFrom { player, .. }
        | GameEvent::CreatureFought { controller: player, .. }
        | GameEvent::Exploited { controller: player, .. }
        | GameEvent::Enlisted { controller: player, .. }
        | GameEvent::BecameRenowned { controller: player, .. }
        | GameEvent::Specialized { controller: player, .. }
        | GameEvent::LifeLost { player, .. }
        | GameEvent::LifeLostToOwnEffect { player, .. }
        | GameEvent::PaidLife { player, .. }
        | GameEvent::ScriedOrSurveiled { player, .. }
        | GameEvent::OpponentCausedYouToDiscard { player, .. }
        | GameEvent::Proliferated { player }
        | GameEvent::SagaFinalChapterResolved { player, .. }
        | GameEvent::Foraged { player }
        | GameEvent::Bent { player, .. }
        | GameEvent::Investigated { player, .. }
        | GameEvent::EvidenceCollected { player }
        | GameEvent::GiftGiven { player }
        | GameEvent::ClassLevelReached { player, .. }
        | GameEvent::PoisonAdded { player, .. }
        | GameEvent::PlayerCountersAdded { player, .. }
        | GameEvent::CardMilled { player, .. }
        | GameEvent::CardMilledAway { player, .. }
        | GameEvent::CardSurveiledIntoGraveyard { player, .. }
        | GameEvent::CardRevealedIntoGraveyard { player, .. }
        | GameEvent::CumulativeUpkeepUnpaid { player, .. }
        | GameEvent::PermanentDestroyedByEffect { controller: player, .. }
        | GameEvent::ManifestedDread { player, .. }
        | GameEvent::ManaAdded { player, .. }
        | GameEvent::ColorlessManaAdded { player, .. }
        | GameEvent::CardLeftGraveyard { player, .. }
        | GameEvent::CardPutIntoGraveyard { player, .. }
        | GameEvent::CardPutIntoHandFromGraveyard { player, .. }
        | GameEvent::MonarchChanged { player }
        | GameEvent::CardCycled { player, .. }
        | GameEvent::EnergyGained { player, .. }
        | GameEvent::Discovered { player, .. }
        | GameEvent::Expended { player, .. }
        | GameEvent::CoinFlipWon { player }
        | GameEvent::ClashWon { player }
        | GameEvent::PermanentReturnedToHand { player, .. }
        | GameEvent::SpellCountered { player, .. }
        | GameEvent::CoinFlipLost { player }
        | GameEvent::DiceRolled { player, .. }
        | GameEvent::PlanarDieRolled { player, .. }
        | GameEvent::Planeswalked { player, .. }
        | GameEvent::SchemeSetInMotion { player, .. }
        | GameEvent::DieResult { player, .. }
        | GameEvent::RolledToVisitAttractions { player, .. }
        | GameEvent::RolledNaturalMax { player }
        | GameEvent::RingTempted { player, .. }
        | GameEvent::ExcessNoncombatDamage { controller: player, .. }
        | GameEvent::ExcessCombatDamage { controller: player, .. }
        | GameEvent::CommittedCrime { player }
        | GameEvent::PlayerSearchedLibrary { player }
        | GameEvent::LibraryShuffled { player, .. }
        | GameEvent::DungeonRoomEntered { player, .. }
        | GameEvent::DungeonCompleted { player }
        | GameEvent::TurnStarted { player, .. } => Some(*player),
        // Player-directed damage: the damaged player is the event actor
        // (a card-directed DamageDealt has to_player: None → falls through).
        GameEvent::DamageDealt { to_player: Some(p), .. } => Some(*p),
        // The copier is the event actor (Ral, Storm Conduit's "cast or copy").
        GameEvent::SpellsCopied { controller, .. } => Some(*controller),
        // For BecameTarget the "actor" is the caster of the spell or
        // ability that picked the target. This drives YourControl /
        // OpponentControl scope checks (Tenured Concocter wants
        // OpponentControl → caster is opponent of source's controller).
        GameEvent::BecameTarget { caster, .. } => Some(*caster),
        // A player target's caster too: "that player" (Leyline of Combustion).
        GameEvent::PlayerBecameTarget { caster, .. } => Some(*caster),
        GameEvent::ChoseTargets { chooser, .. } => Some(*chooser),
        // CR 605 — the player who tapped the land (Price of Glory's off-turn
        // gate reads "that player's turn").
        GameEvent::TappedForMana { player, .. } => Some(*player),
        // Sacrifice is performed by the sacrificed permanent's controller,
        // so YourControl / OpponentControl scope ("whenever an opponent
        // sacrifices") reads correctly.
        GameEvent::CreatureSacrificed { who, .. } => Some(*who),
        GameEvent::PermanentSacrificed { who, .. } => Some(*who),
        // The leaving creature is gone from every zone by dispatch time, so
        // its last controller travels in the event (drives YourControl /
        // OpponentControl scope for Three Tree Scribe).
        GameEvent::CreatureLeftWithoutDying { controller, .. }
        | GameEvent::PermanentLeftBattlefield { controller, .. } => Some(*controller),
        // The dead permanent's last controller drives "a … you control dies".
        GameEvent::PermanentDied { controller, .. } => Some(*controller),
        // DSK Eerie — the unlocking player drives "whenever you fully unlock
        // a Room" (YourControl scope).
        GameEvent::RoomFullyUnlocked { controller, .. } => Some(*controller),
        // CR 903.9 — "your commander": its owner.
        GameEvent::CommanderPutIntoCommandZone { owner, .. } => Some(*owner),
        // MKM — the solving player drives "whenever you solve a Case".
        GameEvent::CaseSolved { controller, .. } => Some(*controller),
        _ => None,
    }
}

/// The "subject" of an event as an `EntityRef` — what the trigger's filter
/// treats as `Selector::TriggerSource`: the card for card events (cast, ETB,
/// attacker, …), the player for player events (life, draw, discard). Lets
/// `Predicate::ValueAtLeast(ManaValueOf(TriggerSource), 5)` find the cast
/// spell on the stack.
///
/// `kind` disambiguates `BlockerDeclared`, shared by `Blocks` (subject =
/// blocker) and `BecomesBlocked` (subject = attacker).
pub(crate) fn event_subject(event: &GameEvent, kind: &EventKind) -> Option<EntityRef> {
    match event {
        GameEvent::SpellCast { card_id, .. } => Some(EntityRef::Card(*card_id)),
        // The spell, or the ability's source, that chose targets (Loki, God
        // of Mischief tells the two apart).
        GameEvent::ChoseTargets { object, .. } => Some(EntityRef::Card(*object)),
        GameEvent::SpellsCopied { copy, .. } => Some(EntityRef::Card(*copy)),
        GameEvent::PermanentEntered { card_id } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::CreatureFought { card_id, .. }
        | GameEvent::Exploited { card_id, .. }
        | GameEvent::Enlisted { card_id, .. }
        | GameEvent::BecameRenowned { card_id, .. }
        | GameEvent::Specialized { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::CreatureDied { card_id } => Some(EntityRef::Card(*card_id)),
        GameEvent::PermanentExiled { card_id } => Some(EntityRef::Card(*card_id)),
        GameEvent::CardExiledFrom { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::PermanentDied { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::PermanentDestroyedByEffect { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::CreatureSacrificed { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::PermanentSacrificed { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::CreatureLeftWithoutDying { card_id, .. }
        | GameEvent::PermanentLeftBattlefield { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::AttackerDeclared(card_id) => Some(EntityRef::Permanent(*card_id)),
        GameEvent::BlockerDeclared { blocker, attacker } => Some(EntityRef::Permanent(
            if matches!(kind, EventKind::BecomesBlocked | EventKind::BecomesBlockedByNOrMore(_)) {
                *attacker
            } else {
                *blocker
            },
        )),
        GameEvent::AttackerWentUnblocked { attacker } | GameEvent::BecameBlocked { attacker } => {
            Some(EntityRef::Permanent(*attacker))
        }
        GameEvent::LandPlayed { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::PermanentTapped { card_id, .. }
        | GameEvent::TappedForMana { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::PermanentUntapped { card_id } => Some(EntityRef::Permanent(*card_id)),
        // CR 702.122/702.171 — bind `Selector::TriggerSource` to the crewed
        // Vehicle / saddled Mount ("that Mount or Vehicle gains …").
        GameEvent::VehicleCrewed { vehicle, .. } => Some(EntityRef::Permanent(*vehicle)),
        GameEvent::MountSaddled { mount, .. } => Some(EntityRef::Permanent(*mount)),
        GameEvent::PermanentPhasedIn { card_id }
        | GameEvent::PermanentPhasedOut { card_id }
        | GameEvent::CumulativeUpkeepUnpaid { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::Explored { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::Connived { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::ExcessNoncombatDamage { card_id, .. } | GameEvent::ExcessCombatDamage { card_id, .. } => {
            Some(EntityRef::Permanent(*card_id))
        }
        GameEvent::BecameMonstrous { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::Transformed { card_id } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::Mutated { card_id } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::TokenCreated { card_id } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::PermanentReturnedToHand { card_id, .. }
        | GameEvent::SpellCountered { card_id, .. } => Some(EntityRef::Card(*card_id)),
        // DSK — bind `Selector::TriggerSource` to the turned-up permanent
        // ("put a +1/+1 counter on it" — Sumala Sentry) and to the Room that
        // was fully unlocked.
        GameEvent::TurnedFaceUp { card_id } => Some(EntityRef::Permanent(*card_id)),
        GameEvent::RoomFullyUnlocked { room, .. } => Some(EntityRef::Permanent(*room)),
        GameEvent::CommanderPutIntoCommandZone { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::CaseSolved { case, .. } => Some(EntityRef::Permanent(*case)),
        // Enrage: the subject is the damaged permanent, so trigger bodies
        // referencing `Selector::TriggerSource` (and the implicit
        // SelfSource scope) bind to the creature that took the damage.
        GameEvent::DamageDealt { to_card: Some(card_id), .. } => Some(EntityRef::Permanent(*card_id)),
        // Damage to a player binds `Selector::TriggerSource` /
        // `PlayerRef::Triggerer` to the damaged player, so "that player …"
        // bodies resolve (Pain Magnification). "Whenever a creature deals
        // damage to you" is the receiver-side wording, so its subject is
        // the dealer (No Mercy, Michiko Konda); dealer-side kinds
        // (`DealsCombatDamageToPlayer`, …) keep the damaged player.
        GameEvent::DamageDealt { to_player: Some(p), from_card, .. } => {
            match (kind, from_card) {
                (EventKind::PlayerDamaged, Some(dealer)) => Some(EntityRef::Permanent(*dealer)),
                _ => Some(EntityRef::Player(*p)),
            }
        }
        // CardDrawn / CardDiscarded carry a card_id — bind
        // `Selector::TriggerSource` to the *card* (not the player) so
        // filters like `Predicate::EntityMatches { what: TriggerSource,
        // filter: IS }` can introspect the drawn/discarded card.
        // Lorehold the Historian's miracle grant relies on this.
        GameEvent::CardDrawn { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::FirstCardDrawnThisTurn { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::NthCardDrawnThisTurn { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::CardDiscarded { card_id, .. } | GameEvent::CardPutIntoGraveyardFromHand { card_id, .. } => {
            Some(EntityRef::Card(*card_id))
        }
        // Bind TriggerSource to the milled card (now in a graveyard) so filter
        // predicates can introspect it ("a creature card put into a graveyard
        // from a library" — Dreadhound). SelfSource milled triggers match by
        // id in the scope check, so this rebind doesn't affect them.
        GameEvent::CardMilled { card_id, .. }
        | GameEvent::CardMilledAway { card_id, .. }
        | GameEvent::CardSurveiledIntoGraveyard { card_id, .. }
        | GameEvent::CardRevealedIntoGraveyard { card_id, .. } => {
            Some(EntityRef::Card(*card_id))
        }
        // Bind TriggerSource to the card put into the graveyard "this way", so
        // Paranormal Analyst's "put a card you put into your graveyard this way
        // into your hand" can return it.
        GameEvent::ManifestedDread { milled, .. } => Some(EntityRef::Card(*milled)),
        // The spell that caused the gain (Firesong and Sunspeaker's filter).
        GameEvent::SpellCausedLifeGain { spell, .. } => Some(EntityRef::Card(*spell)),
        GameEvent::Acted { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::EchoPaid { card_id, .. }
        | GameEvent::CumulativeUpkeepPaid { card_id, .. }
        | GameEvent::TappedForTeamwork { card_id, .. }
        | GameEvent::StickerPlaced { card_id, .. }
        | GameEvent::AttractionOpened { card_id, .. }
        | GameEvent::Conjured { card_id, .. }
        | GameEvent::PrizeClaimed { card_id, .. } => {
            Some(EntityRef::Permanent(*card_id))
        }
        GameEvent::LifeGained { player, .. }
        | GameEvent::CardsExiledFromHandOrBy { player, .. }
        | GameEvent::LifeLost { player, .. }
        | GameEvent::LifeLostToOwnEffect { player, .. }
        | GameEvent::ManaAdded { player, .. }
        | GameEvent::DiscardedBatch { player, .. }
        | GameEvent::EnergyGained { player, .. }
        | GameEvent::Discovered { player, .. }
        | GameEvent::CoinFlipWon { player }
        | GameEvent::ClashWon { player }
        | GameEvent::CoinFlipLost { player }
        | GameEvent::DiceRolled { player, .. }
        | GameEvent::PlanarDieRolled { player, .. }
        | GameEvent::Planeswalked { player, .. }
        | GameEvent::DieResult { player, .. }
        | GameEvent::RolledToVisitAttractions { player, .. }
        | GameEvent::RolledNaturalMax { player }
        | GameEvent::CommittedCrime { player }
        | GameEvent::PlayerSearchedLibrary { player }
        | GameEvent::LibraryShuffled { player, .. }
        | GameEvent::ColorlessManaAdded { player, .. }
        | GameEvent::DungeonCompleted { player }
        | GameEvent::MonarchChanged { player }
        | GameEvent::PoisonAdded { player, .. }
        | GameEvent::PlayerCountersAdded { player, .. } => Some(EntityRef::Player(*player)),
        GameEvent::CardLeftGraveyard { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::SagaFinalChapterResolved { saga, .. } => Some(EntityRef::Card(*saga)),
        GameEvent::CardPutIntoGraveyard { card_id, .. } => Some(EntityRef::Card(*card_id)),
        GameEvent::CardPutIntoHandFromGraveyard { card_id, .. } => Some(EntityRef::Card(*card_id)),
        // Bind `Selector::TriggerSource` to the permanent that received the
        // counters, so "whenever one or more counters are put on a creature, …"
        // payoffs can introspect it / its controller (Auntie Ool's draw-or-drain
        // off her own Ward—Blight; CR 122 / 603.6).
        GameEvent::CounterAdded { card_id, .. } | GameEvent::KeywordCounterAdded { card_id, .. } => {
            Some(EntityRef::Permanent(*card_id))
        }
        GameEvent::CounterRemoved { card_id, .. } => Some(EntityRef::Permanent(*card_id)),
        // CR 701.54 — the Ring-bearer chosen this temptation is the subject,
        // so "whenever you choose a Ring-bearer" payoffs can reference it.
        GameEvent::RingTempted { bearer, player, .. } => bearer
            .map(EntityRef::Permanent)
            .or(Some(EntityRef::Player(*player))),
        // The "subject" of a BecameTarget event is the permanent that
        // became the target — what `Selector::TriggerSource` should bind
        // to for any filter predicate.
        GameEvent::BecameTarget { target, .. } => Some(EntityRef::Permanent(*target)),
        // CardCycled binds TriggerSource to the cycled card (which is
        // now in the controller's graveyard). Used by future "Whenever
        // a player cycles a card" payoffs that introspect the cycled
        // card's printed attributes.
        GameEvent::CardCycled { card_id, .. } | GameEvent::SchemeSetInMotion { card_id, .. } => Some(EntityRef::Card(*card_id)),
        // The subject is the ability's source permanent; `PlayerRef::
        // Triggerer` then resolves to its controller (the activating
        // player — Flamescroll Celebrant's "that player").
        GameEvent::AbilityActivated { source, .. } => Some(EntityRef::Permanent(*source)),
        // Bind TriggerSource to the host the Aura attached to (the "creature
        // you control" in Siona's payoff); the `ToAny` flavour binds the Aura
        // instead, so a body can read both objects (Eriette, the Beguiler).
        GameEvent::AuraAttached { aura, attached_to } => Some(EntityRef::Permanent(
            if matches!(kind, EventKind::AuraAttachedToAny) { *aura } else { *attached_to },
        )),
        // BecameAttached binds the host, so "that creature" reads it.
        GameEvent::AttachmentMoved { attached_to: Some(host), .. } => {
            Some(EntityRef::Permanent(*host))
        }
        _ => None,
    }
}

/// [`EventScope::YourCreatureCombatDamagedOpponent`]: combat damage to an
/// opponent of `you` dealt by a source `you` control. Only attacking and
/// blocking creatures deal combat damage (CR 510.1), so the source needs no
/// type check.
fn your_creature_combat_damaged_opponent(state: &GameState, event: &GameEvent, you: usize) -> bool {
    let GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), combat: true, .. } = event else {
        return false;
    };
    *fc == you && !state.same_team(*p, you)
}

/// Like `event_matches_spec`, but for a player-owned emblem (CR 114) that
/// has no backing permanent. Handles the player-keyed event kinds emblem
/// triggers actually use; scope is resolved against `controller` (the
/// emblem's owner). Step-keyed kinds are dispatched separately in
/// `fire_step_triggers`, so they're rejected here.
pub(crate) fn emblem_event_matches(
    state: &GameState,
    event: &GameEvent,
    spec: &EventSpec,
    controller: usize,
) -> bool {
    // The battlefield walk's own kind matcher, not a second list: a hand-kept
    // whitelist of ten kinds left every other emblem trigger dead (Daretti,
    // Scrap Savant's "whenever an artifact is put into your graveyard").
    if !event_kind_matches(state, event, spec, None) {
        return false;
    }
    match spec.scope {
        EventScope::YourControl | EventScope::SelfSource => {
            actor_for_scope(state, event, &spec.kind).is_some_and(|p| p == controller)
        }
        EventScope::OpponentControl => {
            actor_for_scope(state, event, &spec.kind).is_some_and(|p| !state.same_team(p, controller))
        }
        EventScope::AnyPlayer | EventScope::ActivePlayer | EventScope::AnotherOfYours => true,
        EventScope::YouTapped => matches!(
            event,
            GameEvent::PermanentTapped { actor: Some(a), .. } if *a == controller
        ),
        EventScope::YouPutCounters => counter_placer(state, event).is_some_and(|p| p == controller),
        EventScope::OpponentPutsCountersOnTheirOwn => opponent_put_counters_on_their_own(state, event, controller),
        EventScope::YourCreatureCombatDamagedOpponent => your_creature_combat_damaged_opponent(state, event, controller),
        // The player-damage scopes read only the event, so an emblem (a
        // this-turn delayed trigger, Right of Vengeance) hears them as a
        // permanent would.
        EventScope::YourSourceDamagedOpponent => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), .. }
                if *fc == controller && !state.same_team(*p, controller)
        ),
        EventScope::YourSourceDamagedAnyPlayer => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(_), from_controller: Some(fc), .. } if *fc == controller
        ),
        EventScope::OpponentSourceDamagedYou => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), .. }
                if *p == controller && !state.same_team(*fc, controller)
        ),
        EventScope::SourceDamagedYou => {
            matches!(event, GameEvent::DamageDealt { to_player: Some(p), .. } if *p == controller)
        }
        EventScope::YourSourceDamagedYou => matches!(
            event,
            GameEvent::DamageDealt { to_player: Some(p), from_controller: Some(fc), .. }
                if *p == controller && *fc == controller
        ),
        EventScope::FromYourGraveyard
        | EventScope::FromYourGraveyardAnyPlayer
        | EventScope::FromYourGraveyardSourceDamagedOpponent
        | EventScope::YourPermanentTargetedByOpponent
        | EventScope::YouOrYourPermanentTargetedByOpponent
        | EventScope::YouTargeted
        | EventScope::ChosenPlayerTargeted
        | EventScope::YourCreatureOrCreatureSpellTargetedByOpponent
        | EventScope::YourCreatureTargeted
        | EventScope::OpponentCreatureTargetedByYou
        | EventScope::PlayerOrPermanentTargetedByYourAbility
        | EventScope::EnchantedBySource
        | EventScope::OpponentSourceDamagedYourPermanent
        | EventScope::YourOtherSourceDamagedOpponent
        | EventScope::ControllerAttackedByOpponent
        | EventScope::ControllerPlaneswalkerAttackedByOpponent
        | EventScope::ControllerAttackedDirectlyByOpponent
        | EventScope::OpponentAttackerUnblockedAttackingYou
        | EventScope::OpponentOfYoursAttacked
        | EventScope::AnyPlayerAttacks
        | EventScope::YouAttackedPlayer => false,
    }
}

fn event_card(event: &GameEvent) -> Option<CardId> {
    match event {
        GameEvent::PermanentEntered { card_id }
        | GameEvent::AttractionVisited { card_id }
        | GameEvent::PermanentExiled { card_id }
        | GameEvent::CreatureDied { card_id }
        | GameEvent::PermanentDied { card_id, .. }
        | GameEvent::CreatureSacrificed { card_id, .. }
        | GameEvent::CardCycled { card_id, .. }
        | GameEvent::CardMilled { card_id, .. }
        | GameEvent::CardMilledAway { card_id, .. }
        | GameEvent::CardSurveiledIntoGraveyard { card_id, .. }
        | GameEvent::CardRevealedIntoGraveyard { card_id, .. }
        | GameEvent::PermanentSacrificed { card_id, .. }
        | GameEvent::CreatureLeftWithoutDying { card_id, .. }
        | GameEvent::PermanentLeftBattlefield { card_id, .. }
        | GameEvent::PermanentTapped { card_id, .. }
        | GameEvent::TappedForMana { card_id, .. }
        | GameEvent::PermanentUntapped { card_id }
        | GameEvent::Regenerated { card_id }
        | GameEvent::PermanentPhasedIn { card_id }
        | GameEvent::PermanentPhasedOut { card_id }
        | GameEvent::Explored { card_id, .. }
        | GameEvent::Connived { card_id, .. }
        | GameEvent::ExcessNoncombatDamage { card_id, .. }
        | GameEvent::ExcessCombatDamage { card_id, .. }
        | GameEvent::BecameMonstrous { card_id, .. }
        | GameEvent::Transformed { card_id }
        | GameEvent::Mutated { card_id }
        | GameEvent::TokenCreated { card_id }
        | GameEvent::CounterAdded { card_id, .. }
        | GameEvent::KeywordCounterAdded { card_id, .. }
        | GameEvent::CounterRemoved { card_id, .. }
        | GameEvent::TurnedFaceUp { card_id }
        | GameEvent::ControlChanged { card_id, .. }
        | GameEvent::AttackerDeclared(card_id) => Some(*card_id),
        GameEvent::BlockerDeclared { blocker, .. } => Some(*blocker),
        GameEvent::AttackerWentUnblocked { attacker } | GameEvent::BecameBlocked { attacker } => Some(*attacker),
        // BecameTarget's card is the targeted permanent (used by
        // AnotherOfYours scope checks if any card uses it).
        GameEvent::BecameTarget { target, .. } => Some(*target),
        // Enrage: the damaged permanent (drives AnotherOfYours /
        // YourControl scope checks for "a creature you control is dealt
        // damage" payoffs).
        GameEvent::DamageDealt { to_card: Some(card_id), .. } => Some(*card_id),
        // The activated ability's source — its controller is the actor
        // for YourControl / OpponentControl scope checks (Flamescroll).
        GameEvent::AbilityActivated { source, .. } => Some(*source),
        // The Aura's controller is the actor — "an Aura YOU control became
        // attached" gates on the Aura's controller (Siona).
        GameEvent::AuraAttached { aura, .. } => Some(*aura),
        // The moved attachment is the actor — "this Equipment becomes
        // attached" is a SelfSource trigger on the Equipment.
        GameEvent::AttachmentMoved { attachment, .. } => Some(*attachment),
        // CR 702.122 / 702.171 — the crewed Vehicle / saddled Mount, whose
        // controller is the actor ("whenever a Vehicle you control becomes
        // crewed"; Mobilizer Mech).
        GameEvent::VehicleCrewed { vehicle, .. } => Some(*vehicle),
        GameEvent::MountSaddled { mount, .. } => Some(*mount),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardId;
    use crate::effect::EventSpec;

    /// **The two walkers of the graveyard-resident `SelfSource` family agree.**
    ///
    /// The dispatcher's graveyard walk (`game/mod.rs`) decides whose abilities
    /// are looked at, the `SelfSource` scope arm whether the trigger fires;
    /// both read [`is_graveyard_self_source_kind`]. A kind admitted by only one
    /// silently never fires (`CardDiscarded`, `OpponentCausedYouToDiscard`).
    ///
    /// Add a row here when you add a kind to the predicate.
    #[test]
    fn every_graveyard_self_source_kind_matches_its_own_card() {
        let mut g = crate::game::two_player_game();
        let mine = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        let other = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        assert_ne!(mine, other);
        let source = g.players[0].hand.iter().find(|c| c.id == mine).unwrap().clone();

        type Row = (EventKind, fn(CardId) -> GameEvent);
        let rows: &[Row] = &[
            (EventKind::CardCycled, |id| GameEvent::CardCycled { player: 0, card_id: id, x: 0 }),
            (EventKind::CardMilled, |id| GameEvent::CardMilled { player: 0, card_id: id }),
            (EventKind::CardDiscarded, |id| GameEvent::CardDiscarded { player: 0, card_id: id }),
            (EventKind::OpponentCausedYouToDiscard, |id| {
                GameEvent::OpponentCausedYouToDiscard { player: 0, by: 1, card_id: id }
            }),
            (EventKind::PutIntoGraveyard, |id| GameEvent::CardPutIntoGraveyard {
                player: 0,
                card_id: id,
                is_land: false,
            }),
        ];

        for (kind, build) in rows {
            assert!(
                is_graveyard_self_source_kind(kind),
                "{kind:?} is in this table but not in the predicate the dispatcher gates on"
            );
            let spec = EventSpec::new(kind.clone(), EventScope::SelfSource);
            assert!(
                event_matches_spec(&g, &build(mine), &spec, &source),
                "{kind:?} + SelfSource does not fire off its own card"
            );
            assert!(
                !event_matches_spec(&g, &build(other), &spec, &source),
                "{kind:?} + SelfSource fired off somebody else's card"
            );
        }

        // Negative control: a battlefield-resident kind is not in the family,
        // so the dispatcher's graveyard walk must not admit it.
        assert!(!is_graveyard_self_source_kind(&EventKind::CreatureDied));
    }

    /// **The split matcher agrees with the one-table form it replaced.**
    /// [`event_kind_bits`] (variant half) and [`event_payload_matches`] (payload
    /// half) are checked against [`reference_event_kind_matches`] over a sample
    /// per `GameEvent` variant (several where a payload arm reads them) × every
    /// `EventKind`, with and without a source.
    #[test]
    fn variant_and_payload_halves_agree_with_the_reference_table() {
        use crate::card::CounterType;
        use crate::game::types::{AttackTarget, CastFace, DayNight, Target};
        use crate::TurnStep;
        use EventKind as K;
        use GameEvent as E;
        let _ = AttackTarget::Player(0);

        let mut g = crate::game::two_player_game();
        let mine = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        let source = g.players[0].hand.iter().find(|c| c.id == mine).unwrap().clone();
        let c = CardId(4_242);
        let events: Vec<E> = vec![
            E::StepChanged(TurnStep::Untap),
            E::StepChanged(TurnStep::Upkeep),
            E::TurnStarted { player: 0, turn: 3 },
            E::CardDrawn { player: 0, card_id: c },
            E::FirstCardDrawnThisTurn { player: 0, card_id: c },
            E::NthCardDrawnThisTurn { player: 0, card_id: c, n: 2 },
            E::NthCardDrawnThisTurn { player: 0, card_id: c, n: 3 },
            E::CardDiscarded { player: 0, card_id: c },
            E::CardPutIntoGraveyardFromHand { player: 0, card_id: c },
            E::OpponentCausedYouToDiscard { player: 0, by: 1, card_id: c },
            E::DiscardedBatch { player: 0, count: 2 },
            E::LandPlayed { player: 0, card_id: c, played: true, from_hand: true },
            E::SpellCast { player: 0, card_id: c, face: CastFace::Front },
            E::SpellTargetChanged { card_id: c, new_target: Target::Player(1) },
            E::AbilityActivated { source: c, player: None, exhaust: false, adapt: false, tap_cost: false, sacrificed: false, paid: 0, ninjutsu: false, mana: false, loyalty: false, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::AbilityActivated { source: c, player: None, exhaust: true, adapt: false, tap_cost: true, sacrificed: false, paid: 0, ninjutsu: false, mana: false, loyalty: false, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::AbilityActivated { source: c, player: None, exhaust: false, adapt: true, tap_cost: false, sacrificed: false, paid: 0, ninjutsu: false, mana: false, loyalty: false, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::AbilityActivated { source: c, player: None, exhaust: false, adapt: false, tap_cost: false, sacrificed: true, paid: 0, ninjutsu: false, mana: false, loyalty: false, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::AbilityActivated { source: c, player: None, exhaust: false, adapt: false, tap_cost: false, sacrificed: false, paid: 2, ninjutsu: false, mana: false, loyalty: false, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::AbilityActivated { source: c, player: None, exhaust: false, adapt: false, tap_cost: false, sacrificed: true, paid: 0, ninjutsu: false, mana: true, loyalty: false, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::AbilityActivated { source: c, player: None, exhaust: false, adapt: false, tap_cost: false, sacrificed: false, paid: 0, ninjutsu: false, mana: false, loyalty: true, power_up: false, embalm: false, treasure: false, boast: false, outlast: false, from_graveyard: false },
            E::ManaAdded { player: 0, color: crate::mana::Color::Green, source: Some(c) },
            E::ColorlessManaAdded { player: 0, source: None },
            E::PermanentEntered { card_id: c },
            E::PermanentExiled { card_id: c },
            E::RolledToVisitAttractions { player: 0, result: 3 },
            E::AttractionVisited { card_id: c },
            E::CardExiledFrom { card_id: c, player: 0, from: crate::effect::exile_from::GRAVEYARD },
            E::DamageDealt {
                amount: 2,
                to_player: Some(1),
                to_card: None,
                combat: true,
                from_controller: Some(0),
                from_card: Some(mine),
            },
            E::DamageDealt {
                amount: 2,
                to_player: Some(1),
                to_card: None,
                combat: false,
                from_controller: Some(0),
                from_card: Some(mine),
            },
            E::DamageDealt {
                amount: 2,
                to_player: None,
                to_card: Some(c),
                combat: true,
                from_controller: Some(0),
                from_card: Some(mine),
            },
            E::DamageDealt {
                amount: 2,
                to_player: None,
                to_card: Some(c),
                combat: false,
                from_controller: Some(0),
                from_card: None,
            },
            E::DamageDealt {
                amount: 2,
                to_player: None,
                to_card: Some(c),
                combat: false,
                from_controller: None,
                from_card: None,
            },
            E::DamagePrevented { amount: 1, to_player: Some(0), to_card: None },
            E::LifeLost { player: 0, amount: 1 },
            E::LifeLostToOwnEffect { player: 0, amount: 1 },
            E::LifeGained { player: 0, amount: 1 },
            E::SpellCausedLifeGain { player: 0, spell: c, amount: 1 },
            E::EchoPaid { card_id: c, controller: 0 },
            E::CumulativeUpkeepPaid { card_id: c, controller: 0, black_or_red: 0 },
            E::StickerPlaced { card_id: c, player: 0, kind: crate::sticker::StickerKinds::ART },
            E::AttractionOpened { card_id: c, player: 0 },
            E::PrizeClaimed { card_id: c, player: 0 },
            E::Sought { player: 0, count: 1 },
            E::Acted { act: crate::effect::KeywordAct::SoughtCard, player: 0, card_id: c },
            E::Acted { act: crate::effect::KeywordAct::CrankedContraption, player: 0, card_id: c },
            E::Acted { act: crate::effect::KeywordAct::PutIntoHandFromLibrary, player: 0, card_id: c },
            E::Conjured { player: 0, count: 1, card_id: c },
            E::DidAtRandom { player: 0 },
            E::Clashed { player: 0, won: true },
            E::FacedDilemma { player: 0 },
            E::CardsPutIntoLibrary { player: 0, count: 1 },
            E::TappedForTeamwork { card_id: c, controller: 0 },
            E::CardsExiledFromHandOrBy { player: 0, count: 1 },
            E::CreatureFought { card_id: c, controller: 0 },
            E::PaidLife { player: 0, amount: 1 },
            E::ScriedOrSurveiled { player: 0, surveil: false, looked_at: 1 },
            E::ScriedOrSurveiled { player: 0, surveil: true, looked_at: 1 },
            E::Proliferated { player: 0 },
            E::SagaFinalChapterResolved { player: 0, saga: c, mana_value: 3 },
            E::Foraged { player: 0 },
            E::Bent { player: 0, kind: crate::effect::BendKind::Earth },
            E::Investigated { player: 0, first_this_turn: true },
            E::Exploited { card_id: c, controller: 0, power: 0, human: false, token: false },
            E::Enlisted { card_id: c, controller: 0 },
            E::BecameRenowned { card_id: c, controller: 0 },
            E::Specialized { card_id: c, controller: 0, from_graveyard: true },
            E::EvidenceCollected { player: 0 },
            E::GiftGiven { player: 0 },
            E::ClassLevelReached { source: c, player: 0, level: 2 },
            E::Expended { player: 0, total: 4 },
            E::EnergyGained { player: 0, amount: 1 },
            E::CommittedCrime { player: 0 },
            E::PlayerSearchedLibrary { player: 0 },
            E::LibraryShuffled { player: 0, cause: None },
            E::TappedForMana { card_id: c, player: 0 },
            E::Voted { player: 0, choice: "x".into() },
            E::VotingFinished,
            E::CoinFlipWon { player: 0 },
            E::ClashWon { player: 0 },
            E::DungeonRoomEntered { player: 0, dungeon: "d".into(), room: "r".into() },
            E::DungeonCompleted { player: 0 },
            E::CoinFlipLost { player: 0 },
            E::DiceRolled { player: 0, count: 1, high: 6 },
            E::PlanarDieRolled { player: 0, face: crate::game::types::PlanarFace::Chaos },
            E::Planeswalked { player: 0, card_id: c },
            E::SchemeSetInMotion { player: 0, card_id: c },
            E::DieResult { player: 0, result: 6 },
            E::RolledNaturalMax { player: 0 },
            E::CreatureDied { card_id: c },
            E::PermanentDied { card_id: c, controller: 0, is_creature: true, is_artifact: false },
            E::PermanentDied { card_id: c, controller: 0, is_creature: false, is_artifact: true },
            E::PermanentDied { card_id: c, controller: 0, is_creature: false, is_artifact: false },
            E::CreatureSacrificed { card_id: c, who: 0 },
            E::PermanentSacrificed { card_id: c, who: 0 },
            E::CreatureLeftWithoutDying { card_id: c, controller: 0 },
            E::PumpApplied { card_id: c, power: 1, toughness: 1 },
            E::CounterAdded { card_id: c, counter_type: CounterType::PlusOnePlusOne, count: 1, placer: None },
            E::CounterAdded { card_id: c, counter_type: CounterType::MinusOneMinusOne, count: 1, placer: None },
            E::KeywordCounterAdded {
                card_id: c,
                keyword: crate::card::Keyword::Vigilance,
                count: 1,
                placer: None,
            },
            E::CounterRemoved { card_id: c, counter_type: CounterType::PlusOnePlusOne, count: 1 },
            E::CounterRemoved {
                card_id: c,
                counter_type: CounterType::MinusOneMinusOne,
                count: 1,
            },
            E::PermanentTapped { card_id: c, actor: None, as_attacker: false },
            E::PermanentUntapped { card_id: c },
            E::MountSaddled { mount: c, riders: vec![mine], resolved: false },
            E::MountSaddled { mount: c, riders: vec![mine], resolved: true },
            E::PermanentPhasedOut { card_id: c },
            E::PermanentPhasedIn { card_id: c },
            E::CumulativeUpkeepUnpaid { card_id: c, player: 0 },
            E::ControlChanged { card_id: mine, from: 1, to: 0 },
            E::ControlChanged { card_id: mine, from: 0, to: 1 },
            E::ControlChanged { card_id: c, from: 1, to: 0 },
            E::ControlChanged { card_id: mine, from: 0, to: 0 },
            E::Explored { card_id: c, controller: 0, explored_land: true },
            E::Connived { card_id: c, controller: 0 },
            E::ExcessNoncombatDamage { card_id: c, controller: 1, amount: 2 },
            E::ExcessCombatDamage { card_id: c, controller: 1, amount: 2 },
            E::Discovered { player: 0, value: 3 },
            E::BecameMonstrous { card_id: c, n: 2 },
            E::Transformed { card_id: c },
            E::Flipped { card_id: c },
            E::Mutated { card_id: c },
            E::TurnedFaceUp { card_id: c },
            E::TokenCreated { card_id: c },
            E::PermanentReturnedToHand { card_id: c, player: 0 },
            E::SpellCountered { card_id: c, player: 0 },
            E::CardMilled { player: 0, card_id: c },
            E::CardSurveiledIntoGraveyard { player: 0, card_id: c },
            E::CardRevealedIntoGraveyard { player: 0, card_id: c },
            E::PermanentDestroyedByEffect {
                card_id: c,
                controller: 0,
                destroyer: 1,
                is_creature: true,
            },
            E::ManifestedDread { player: 0, milled: c },
            E::ScryPerformed { player: 0, looked_at: 1, bottomed: 0 },
            E::ScryPerformed { player: 0, looked_at: 2, bottomed: 1 },
            E::AttackerDeclared(c),
            E::BlockerDeclared { blocker: c, attacker: mine },
            E::AttackerWentUnblocked { attacker: c },
            E::BecameBlocked { attacker: c },
            E::CombatResolved,
            E::FirstStrikeDamageResolved,
            E::TopCardRevealed { player: 0, card_name: "x", is_land: false },
            E::AttachmentMoved { attachment: c, attached_to: Some(mine) },
            E::AttachmentMoved { attachment: c, attached_to: None },
            E::AuraAttached { aura: c, attached_to: mine },
            E::VehicleCrewed { vehicle: c, crew: vec![mine], resolved: false },
            E::VehicleCrewed { vehicle: c, crew: vec![mine], resolved: true },
            E::RoomFullyUnlocked { room: c, controller: 0 },
            E::CommanderPutIntoCommandZone { card_id: c, owner: 0 },
            E::CaseSolved { case: c, controller: 0 },
            E::PoisonAdded { player: 0, amount: 1, placer: None },
            E::PlayerCountersAdded { player: 0, kind: crate::game::types::PlayerCounter::Rad, amount: 1, placer: None },
            E::MonarchChanged { player: 0 },
            E::InitiativeTaken { player: 0 },
            E::CityBlessingGained { player: 0 },
            E::RingTempted { player: 0, level: 1, bearer: None },
            E::DayNightChanged { day_night: DayNight::Day, was_transition: true },
            E::DayNightChanged { day_night: DayNight::Night, was_transition: false },
            E::LoyaltyAbilityActivated { planeswalker: c, loyalty_change: 1 },
            E::LoyaltyChanged { card_id: c, new_loyalty: 3 },
            E::PlaneswalkerDied { card_id: c },
            E::SpellsCopied { copy: c, count: 1, controller: 0 },
            E::SurveilPerformed { player: 0, looked_at: 1, graveyarded: 1 },
            E::CardLeftGraveyard { player: 0, card_id: c },
            E::CardPutIntoGraveyard { player: 0, card_id: c, is_land: true },
            E::CardPutIntoGraveyard { player: 0, card_id: c, is_land: false },
            E::CardPutIntoHandFromGraveyard { player: 0, card_id: c },
            E::BecameTarget { target: c, caster: 0, by: None },
            E::ChoseTargets { chooser: 0, object: c },
            E::Regenerated { card_id: c },
            E::CardCycled { player: 0, card_id: c, x: 0 },
            E::PlayerConceded { player: 0 },
            E::GameOver { winner: None },
            E::GameRestarted { starter: 0 },
        ];
        let kinds: Vec<K> = vec![
            K::EntersBattlefield,
            K::CreatureDied,
            K::CreatureOrArtifactDied,
            K::PermanentDied,
            K::CreatureSacrificed,
            K::PermanentSacrificed,
            K::PermanentLeavesBattlefield,
            K::PermanentDestroyedByEffect,
            K::CreatureLeavesBattlefieldNotDying,
            K::CardDrawn,
            K::FirstCardDrawnThisTurn,
            K::NthCardDrawnThisTurn(2),
            K::CardDiscarded,
            K::PutIntoGraveyardFromHand,
            K::OpponentCausedYouToDiscard,
            K::LandPlayed,
            K::SpellCast,
            K::SpellCopied,
            K::Attacks,
            K::YouAttack,
            K::Blocks,
            K::BecomesBlocked,
            K::BlocksNOrMore(2),
            K::BecomesBlockedByNOrMore(2),
            K::Regenerated,
            K::AttacksAndIsntBlocked,
            K::DealsCombatDamageToPlayer,
            K::DealsDamageToPlayer,
            K::DealsCombatDamageToPlaneswalker,
            K::ControllerDealtCombatDamage,
            K::DealsCombatDamageToCreature,
            K::DealsDamageToCreature,
            K::DealsCombatDamage,
            K::DealsDamage,
            K::DealtDamage,
            K::DealtCombatDamage,
            K::DealtExcessDamage { noncombat_only: true },
            K::DealtExcessDamage { noncombat_only: false },
            K::PlayerDealtNoncombatDamage,
            K::YourSourceDealtNoncombatDamageEqualToToughness,
            K::PlayerDamaged,
            K::YourInstantOrSorceryDealtDamage,
            K::YourInstantOrSorceryDealtDamageToPlayer,
            K::LifeGained,
            K::CardsExiledFromHandOrByYou,
            K::Fights,
            K::PaidLife,
            K::ScriedOrSurveiled,
            K::Scried,
            K::Surveilled,
            K::Milled,
            K::DungeonCompleted,
            K::Proliferated,
            K::SagaFinalChapterResolved,
            K::Foraged,
            K::Performed(crate::effect::KeywordAct::Investigated { first_only: true }),
            K::Performed(crate::effect::KeywordAct::Exploited),
            K::Performed(crate::effect::KeywordAct::ExploitedNonHuman),
            K::Performed(crate::effect::KeywordAct::ExploitedNontoken),
            K::Performed(crate::effect::KeywordAct::Enlisted),
            K::Performed(crate::effect::KeywordAct::BecameRenowned),
            K::Performed(crate::effect::KeywordAct::DieResult),
            K::Performed(crate::effect::KeywordAct::Bent(None)),
            K::Performed(crate::effect::KeywordAct::SpellCausedLifeGain),
            K::Performed(crate::effect::KeywordAct::EchoPaid),
            K::Performed(crate::effect::KeywordAct::CumulativeUpkeepPaid),
            K::Performed(crate::effect::KeywordAct::StickerPlaced(crate::sticker::StickerKinds::ANY)),
            K::Performed(crate::effect::KeywordAct::OpenedAttraction),
            K::Performed(crate::effect::KeywordAct::ClaimedPrize),
            K::Performed(crate::effect::KeywordAct::Sought),
            K::Performed(crate::effect::KeywordAct::SoughtCard),
            K::Performed(crate::effect::KeywordAct::CrankedContraption),
            K::Performed(crate::effect::KeywordAct::PutIntoHandFromLibrary),
            K::Performed(crate::effect::KeywordAct::CountersRemoved),
            K::Performed(crate::effect::KeywordAct::Specialized),
            K::Performed(crate::effect::KeywordAct::SpecializedFromGraveyard),
            K::Performed(crate::effect::KeywordAct::Conjured),
            K::Performed(crate::effect::KeywordAct::DidAtRandom),
            K::Performed(crate::effect::KeywordAct::Clashed),
            K::Performed(crate::effect::KeywordAct::FacedDilemma),
            K::Performed(crate::effect::KeywordAct::RolledToVisit),
            K::Performed(crate::effect::KeywordAct::CardsPutIntoLibrary),
            K::Performed(crate::effect::KeywordAct::TappedForTeamwork),
            K::Performed(crate::effect::KeywordAct::ScryBottomed),
            K::Performed(crate::effect::KeywordAct::PlanarDieRolled),
            K::Performed(crate::effect::KeywordAct::PlanarBlankRolled),
            K::EvidenceCollected,
            K::GiftGiven,
            K::PlayerCountersAdded,
            K::RingTempted,
            K::Expend,
            K::ClassLevelReached,
            K::LifeLost,
            K::StepBegins(TurnStep::Untap),
            K::StepBegins(TurnStep::Upkeep),
            K::SetInMotion,
            K::ChaosEnsues,
            K::PlaneswalkedAwayFrom,
            K::Encountered,
            K::TurnBegins,
            K::CounterAdded(CounterType::PlusOnePlusOne),
            K::CounterAdded(CounterType::MinusOneMinusOne),
            K::CounterRemoved(CounterType::PlusOnePlusOne),
            K::CounterRemoved(CounterType::MinusOneMinusOne),
            K::AnyCounterAdded,
            K::AbilityActivated,
            K::AbilityActivatedWith(crate::effect::ActivationTrait::Exhaust),
            K::AbilityActivatedWith(crate::effect::ActivationTrait::Adapt),
            K::AbilityActivatedWith(crate::effect::ActivationTrait::Sacrifice),
            K::AbilityActivatedWith(crate::effect::ActivationTrait::ManaWithoutTap),
            K::AbilityActivatedWith(crate::effect::ActivationTrait::Loyalty),
            K::AbilityActivatedWith(crate::effect::ActivationTrait::TreasureMana),
            K::CardLeftGraveyard,
            K::CardExiled,
            K::CardExiledFrom(crate::effect::exile_from::GRAVEYARD),
            K::BecameTarget,
            K::ChoseTargets,
            K::CardCycled,
            K::CardMilled,
            K::ManifestedDread,
            K::BecomesUntapped,
            K::Tapped,
            K::CrewsOrSaddles { main_phase_only: false },
            K::CrewsOrSaddles { main_phase_only: true },
            K::PhasesIn,
            K::PhasesOut,
            K::CumulativeUpkeepUnpaid,
            K::GainedControlOfThis,
            K::LostControl { yours: false },
            K::LostControl { yours: true },
            K::Explored,
            K::Connived,
            K::Discovered,
            K::BecameMonstrous,
            K::EnergyGained,
            K::WonContest { clash: false },
            K::WonContest { clash: true },
            K::LostCoinFlip,
            K::VotingFinished,
            K::RolledDice,
            K::DiscardedOneOrMore,
            K::AuraAttached,
            K::AuraAttachedToAny,
            K::BecameAttached,
            K::Transformed,
            K::VisitedAttraction,
            K::Mutated,
            K::TurnedFaceUp,
            K::TokenCreated,
            K::DoorUnlocked,
            K::RoomFullyUnlocked,
            K::CommanderPutIntoCommandZone,
            K::CaseSolved,
            K::LandPutIntoGraveyard,
            K::PutIntoGraveyard,
            K::PutIntoHandFromGraveyard,
            K::DayNightChanged,
            K::CommittedCrime,
            K::BecomesPlotted,
            K::PlayerSearchedLibrary,
            K::LibraryShuffled,
            K::PermanentReturnedToHand,
            K::TappedForMana,
            K::SpellCountered,
            K::BecameMonarch,
        ];
        // Every variant owns one bit, and a payload does not move it.
        let mut seen = std::collections::HashMap::new();
        for k in &kinds {
            let bit = k.bit();
            assert_eq!(bit.count_ones(), 1, "{k:?}");
            if let Some(prev) = seen.insert(bit, std::mem::discriminant(k)) {
                assert_eq!(prev, std::mem::discriminant(k), "{k:?} shares a bit");
            }
        }
        assert_eq!(K::StepBegins(TurnStep::Untap).bit(), K::StepBegins(TurnStep::Draw).bit());

        let mut matched = 0usize;
        for ev in &events {
            for k in &kinds {
                let spec = EventSpec::new(k.clone(), EventScope::AnyPlayer);
                for src in [None, Some(&source)] {
                    let got = event_kind_matches(&g, ev, &spec, src);
                    let want = reference_event_kind_matches(&g, ev, &spec, src);
                    assert_eq!(got, want, "{k:?} vs {ev:?} (source {})", src.is_some());
                    matched += usize::from(got);
                    // The gate the dispatcher asks is implied by the match.
                    if got {
                        assert_ne!(event_kind_bits(ev) & k.bit(), 0, "{k:?} vs {ev:?}");
                    }
                }
            }
        }
        // The sample is wide enough to have exercised the table, not a
        // vacuous all-false walk.
        assert!(matched > 100, "{matched}");
    }
}
