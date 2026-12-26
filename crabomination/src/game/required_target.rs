//! CR 601.2c + 601.2 — a spell announces a target for each target it requires,
//! and a cast that can't complete a step is illegal. A cast arriving with no
//! slot-0 target is rejected when slot 0 is required: nothing aims an empty
//! slot later, so such a spell used to resolve for nobody.

use super::GameState;
use crate::card::CardInstance;
use crate::effect::Effect;

impl GameState {
    /// Whether an instant, sorcery or Aura (CR 303.4a) cast with **no** targets
    /// requires a slot-0 target: a spell on the stack counts like a permanent
    /// (Counterspell over an empty stack is no cast). Slots the card marks
    /// optional ("up to one") never count, nor does a filter only a kicker or
    /// mode it wasn't cast with asks for.
    pub(crate) fn required_target_missing(
        &self,
        card: &CardInstance,
        effect: &Effect,
        mode: Option<usize>,
        kicked: bool,
        x: u32,
    ) -> bool {
        let def = &card.definition;
        (def.is_instant() || def.is_sorcery() || def.is_aura())
            && (slot0_required(effect, mode, kicked, x) || self.opponent_pick_impossible(effect, card.controller, card.id))
    }

    /// The gate every player cast path asks after its own slot prompts: a cast
    /// that announces nothing for a required slot 0 of `effect` (the face being
    /// cast) is illegal (CR 601.2c), whatever slots 1+ name. Hand and flashback
    /// casts ask it inline.
    pub(crate) fn announced_required_target(
        &self,
        card: &CardInstance,
        effect: &Effect,
        target: Option<&crate::game::types::Target>,
        mode: Option<usize>,
        kicked: bool,
        x: Option<u32>,
    ) -> Result<(), crate::game::GameError> {
        if target.is_none() && self.required_target_missing(card, effect, mode, kicked, x.unwrap_or(0))
        {
            return Err(crate::game::GameError::TargetRequired);
        }
        Ok(())
    }
}

/// CR 115.1 / 601.2c — a hand-cast instant or sorcery whose body names no
/// target: a target sent for it was stored, and a Wrath whose stray creature
/// left in response fizzled (CR 608.2b). Read off the promised gift's body
/// (CR 702.174), and never for a permanent spell (its cast target feeds an entry
/// trigger: evoke, echo, detain), a mode chosen later, or a half-card probe.
pub(crate) fn spell_has_no_target_slot(spell: &CardInstance) -> bool {
    let d = &spell.definition;
    let body = match d.gift.as_ref() {
        Some(g) if spell.gift_promised => &g.gifted_effect,
        _ => &d.effect,
    };
    let cast_modal = matches!(body, Effect::Spree { .. } | Effect::Tiered { .. } | Effect::Escalate { .. });
    !spell.has_face_view() && !d.is_permanent() && !cast_modal && !has_mode_choice(body) && !body.requires_target()
}

/// Whether `effect` requires a slot-0 target (CR 601.2c, and CR 602.2b for
/// an activated ability): declared, not optional, and not behind a mode chosen
/// later.
pub(crate) fn slot0_required(effect: &Effect, mode: Option<usize>, kicked: bool, x: u32) -> bool {
    if effect.target_filter_for_slot_in_mode_kicked(0, mode, kicked).is_none()
        || effect.target_slot_optional_x(0, mode, x)
        || effect.slot_owner(0, mode).is_some_and(deferred)
        || under_may(effect)
    {
        return false;
    }
    // A mode picked here narrows to that mode; any other mode choice
    // (unpicked, "choose N", points) settles later, so the gate stays out.
    let view = match (effect, mode) {
        (Effect::ChooseMode(modes), Some(m)) => match modes.get(m) {
            Some(v) => v,
            None => return false,
        },
        _ => effect,
    };
    !has_mode_choice(view)
}

pub(super) fn has_mode_choice(e: &Effect) -> bool {
    if matches!(
        e,
        Effect::ChooseMode(_)
            | Effect::ChooseN { .. }
            | Effect::ChooseUpToN { .. }
            | Effect::ChooseModesCast { .. }
            | Effect::ChooseModesByPoints { .. }
            | Effect::ChooseUnchosenMode { .. }
            | Effect::ChooseUnchosenModeThisTurn { .. } | Effect::ChooseModeNotLastCombat { .. }
            | Effect::ChooseOneAmong { .. }
            | Effect::ChooseSomeAmong { .. }
            | Effect::ChoosePerManaValue { .. }
            | Effect::ChooseOneAtRandomAmong { .. }
    ) {
        return true;
    }
    let mut found = false;
    e.for_each_inner(&mut |inner| found |= has_mode_choice(inner));
    found
}

/// A body that resolves later — a delayed trigger or a replacement of your
/// next draw — whose "target" is chosen when it fires or applies, not as the
/// spell is cast or the ability activated (Words of War, Ride the Avalanche).
pub(crate) fn deferred(e: &Effect) -> bool {
    matches!(
        e,
        Effect::ReplaceYourNextDrawThisTurn { .. }
            | Effect::DelayUntil { .. }
            | Effect::DelayUntilWithCapture { .. }
            | Effect::OnAttackedUntilYourNextTurn { .. }
            | Effect::OnMatchingAttacksThisTurn { .. }
            | Effect::OnMatchingBlocksThisTurn { .. }
            | Effect::CreaturesYouControlEnteringThisTurn { .. }
            | Effect::CreaturesYouControlDyingThisTurn { .. }
            | Effect::WheneverCreatureDiesThisTurn { .. }
            | Effect::WheneverCreatureDamagedByDiesThisTurn { .. }
            | Effect::WheneverDealtDamageThisTurn { .. }
            | Effect::WheneverCreatureEntersThisTurn { .. }
            | Effect::WheneverCreatureEntersUntilYourNextTurn { .. }
            | Effect::CreaturesYouControlDealingCombatDamageThisTurn { .. }
            | Effect::MatchingCreaturesDealingCombatDamageBatchThisTurn { .. }
            | Effect::NameCardThenNamedCreatureCombatDamageThisTurn { .. }
            | Effect::WheneverYouGainLifeThisTurn { .. }
            | Effect::WheneverCombatDamageToYouPreventedThisTurn { .. }
            | Effect::WheneverOpponentMakesYouDiscardThisTurn { .. }
            | Effect::WheneverCardEntersOpponentGraveyardThisTurn { .. }
            | Effect::OnEachSpellCastThisTurn { .. }
            | Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { .. }
            | Effect::OnYourNextSpellCastThisTurn { .. }
            | Effect::OnYourNextExhaustActivationThisTurn { .. }
            | Effect::OnYourNextAttackThisTurn { .. }
            | Effect::OnYourNextInstantSorceryThisTurn { .. }
            | Effect::OnYourNextSpellOfTypeThisTurn { .. }
            | Effect::OnYourNextSpellMatchingThisTurn { .. }
            | Effect::OnYourNextNamedSpellThisTurn { .. }
            | Effect::AtEachCombatThisTurn { .. }
            | Effect::AtTheAddedCombat { .. }
            | Effect::WhenLastCreatedTokenLeaves { .. }
    )
}

/// Slot 0 is declared inside a "you may" wrapper — the catalog's shape for
/// "up to one target" on an ability (Geyadrone Dihada's +1), so the slot may
/// be left empty.
fn under_may(e: &Effect) -> bool {
    let declares = |x: &Effect| x.target_filter_for_slot_in_mode_kicked(0, None, false).is_some();
    match e {
        Effect::Seq(v) => v.iter().find(|x| declares(x)).is_some_and(under_may),
        Effect::MayDo { body, .. }
        | Effect::MayDoBy { body, .. }
        | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
        | Effect::MayPayBy { body, .. }
        | Effect::MayPayLife { body, .. }
        | Effect::MaySacrifice { then: body, .. }
        | Effect::MayTap { then: body, .. }
        | Effect::MayDiscard { then: body, .. } => declares(body),
        _ => false,
    }
}
