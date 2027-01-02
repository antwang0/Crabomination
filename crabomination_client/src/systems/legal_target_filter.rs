//! Client-side enumeration of legal targets for cast-time targeting.
//!
//! The engine surfaces `Decision::ChooseTarget` (with a pre-computed legal
//! list) only for triggered-ability targeting. For spells cast from hand,
//! the client just opens a targeting cursor and submits whatever the user
//! clicks — legality is validated on the server *after* the cast. That
//! leaves the highlight rings empty during the most common targeting
//! flow.
//!
//! This module fills the gap by re-running the engine's selection
//! requirement against the `ClientView` data (battlefield + players),
//! looking the card definition up in the catalog so we can read its
//! effect's slot-0 filter. The evaluator covers the predicate variants
//! that actually appear on cast-time targets — colour / mana-value / X
//! checks fall through to "permissive" so we don't accidentally hide a
//! legal target on an unsupported predicate.
//!
//! For a card that isn't in the catalog (custom decks, future formats)
//! the helper returns `None` and the caller leaves `LegalTargets`
//! unpopulated — the existing "highlight everything" fallback then
//! applies.

use std::collections::HashSet;

use bevy::prelude::{Res, ResMut};
use crabomination::card::SelectionRequirement;
use crabomination::net::{ClientView, PermanentView, PlayerView};

use crate::game::LegalTargets;

/// Ring what an ability, an Equipment or a cast being aimed may be aimed at, whichever menu, key or click began it.
pub fn ring_the_aimed(
    view: Res<crate::net_plugin::CurrentView>,
    targeting: Res<crate::game::TargetingState>,
    mut legal: ResMut<LegalTargets>,
) {
    if !targeting.active || legal.enumerated || targeting.pending_decision_target {
        return;
    }
    if let Some(found) = view.0.as_ref().and_then(|cv| of_the_aimed(cv, &targeting).or_else(|| of_the_cast(cv, &targeting))) {
        *legal = found;
    }
}

/// The engine's word on it ([`ClientView::aims`]).
fn of_the_aimed(cv: &ClientView, targeting: &crate::game::TargetingState) -> Option<LegalTargets> {
    use crabomination::net::Aimed;
    let of = match (targeting.pending_ability_source, targeting.pending_ability_index) {
        (Some(source), Some(index)) if targeting.pending_ability_is_loyalty => Aimed::Loyalty { source, index },
        (Some(source), Some(index)) => Aimed::Ability { source, index, mode: targeting.pending_ability_mode },
        _ => Aimed::Equip(targeting.pending_equip_source.or(targeting.pending_reconfigure_source)?),
    };
    let aim = cv.aims.iter().find(|a| a.of == of)?;
    let (Aimed::Ability { source, .. } | Aimed::Loyalty { source, .. } | Aimed::Equip(source)) = of;
    let text = if matches!(of, Aimed::Equip(_)) { "attach it to one of yours" } else { &aim.text };
    Some(LegalTargets {
        permanents: aim.permanents.iter().copied().collect(),
        players: aim.players.iter().copied().collect(),
        enumerated: true,
        source_name: cv.name_of(source).unwrap_or_default(),
        description: text.to_string(),
        declinable: false,
    })
}

/// The cast being aimed, by its own effect: kicked, from the command zone, a modal card's back, a prepare spell. Not a
/// half, a gift or a spree, whose targets their pickers don't say.
fn of_the_cast(cv: &ClientView, targeting: &crate::game::TargetingState) -> Option<LegalTargets> {
    use crate::game::HandCastVariant as V;
    let def_of = |id| crabomination::catalog::lookup_by_name(&cv.name_of(id)?);
    if let Some(id) = targeting.pending_prepare_source {
        let spell = def_of(id)?.prepare_spell.as_ref()?.clone();
        return Some(enumerate(cv, spell.name, &spell.effect, None, false));
    }
    let def = def_of(targeting.pending_card_id?)?;
    let other = targeting.pending_omen
        || targeting.pending_gift
        || targeting.pending_reinforce
        || targeting.pending_split
        || targeting.pending_way.is_some()
        || !targeting.pending_kicker_options.is_empty()
        || !matches!(targeting.pending_cast_variant, None | Some(V::CommandZone | V::Buyback));
    if other {
        return None;
    }
    let face = if targeting.back_face_pending { def.back_face.as_deref()? } else { &def };
    Some(enumerate(cv, face.name, &face.effect, targeting.pending_mode, targeting.pending_kicked))
}

/// Walk the card's effect tree, pick the slot-0 filter for `mode`, and
/// evaluate it against every battlefield permanent + player. Returns
/// `None` when the card isn't found in the catalog (in which case the
/// caller should leave `LegalTargets` empty so the targeting cursor falls
/// back to its "highlight everything" behaviour).
pub fn enumerate_for_cast(
    cv: &ClientView,
    card_name: &str,
    mode: Option<usize>,
) -> Option<LegalTargets> {
    let def = crabomination::catalog::lookup_by_name(card_name)?;
    Some(enumerate(cv, card_name, &def.effect, mode, false))
}

fn enumerate(
    cv: &ClientView,
    card_name: &str,
    effect: &crabomination::effect::Effect,
    mode: Option<usize>,
    kicked: bool,
) -> LegalTargets {
    let filter = effect
        .target_filter_for_slot_in_mode_kicked(0, mode, kicked)
        .cloned()
        .unwrap_or(SelectionRequirement::Any);

    let mut out = LegalTargets {
        permanents: HashSet::new(),
        players: HashSet::new(),
        // The set is now authoritative for this card — even if it ends up
        // empty (no legal target), the highlight must not fall back to
        // "highlight everything".
        enumerated: true,
        // Slot 0's own prompt. This used to be left empty with a note that
        // the caller would build the text, but nothing ever did: the hint
        // read a bare "Click / Enter on a target", so a multi-slot spell gave
        // no clue which half you were aiming. Together as One asks for a
        // player to draw X and then for any target to take X, and the first
        // pick said nothing at all.
        source_name: card_name.to_string(),
        description: effect.target_slot_text(0, mode).unwrap_or_default(),
        // Cast-time slot 0 is never optional; only the engine's
        // `ChooseTarget` decisions carry an "up to N" flag.
        declinable: false,
    };
    let ignore = viewer_hexproof_ignores(cv);
    let board = BoardCtx::new(cv);
    for p in &cv.players {
        // Skip an opponent shielded by hexproof (CR 702.11) — the server would
        // reject the cast. `has_hexproof` is already surfaced from the viewer's
        // perspective, so a Kaya-controlling viewer sees the opponent as legal.
        if p.seat != cv.your_seat && p.has_hexproof {
            continue;
        }
        // CR 801.4 — a seat outside your range of influence can't be targeted.
        if !p.in_your_range {
            continue;
        }
        // An undecidable player predicate stays permissive, like the
        // permanent side: the server has the final word.
        if evaluate_player(&filter, p, cv).unwrap_or(true) {
            out.players.insert(p.seat);
        }
    }
    // A counterspell's slot is a *stack* item, not a permanent or player
    // (Quandrix Charm's "counter target spell"). Without these the
    // enumeration came back empty, the cursor lit nothing, and the click
    // had nowhere to land.
    if filter_can_match_spell(&filter) {
        for item in &cv.stack {
            if let crabomination::net::StackItemView::Known(k) = item
                && k.kind == crabomination::net::StackItemKind::Spell
            {
                out.permanents.insert(k.source);
            }
        }
    }
    for perm in &cv.battlefield {
        if untargetable_by_hexproof_or_shroud(perm, perm.controller == cv.your_seat, ignore) {
            continue;
        }
        if evaluate_permanent(&filter, perm, &board).unwrap_or(true) {
            out.permanents.insert(perm.id);
        }
    }
    out
}

/// How the viewer's static abilities let them ignore an opponent's hexproof
/// (CR 702.11 — Glaring Spotlight ignores *creature* hexproof; Kaya, Bane of the
/// Dead ignores it broadly). Computed from the viewer's own battlefield via the
/// catalog, mirroring `GameState::player_ignores_*_hexproof`.
#[derive(Clone, Copy, Default)]
struct HexproofIgnore {
    creatures: bool,
    broad: bool,
}

fn viewer_hexproof_ignores(cv: &ClientView) -> HexproofIgnore {
    use crabomination::effect::StaticEffect;
    let mut out = HexproofIgnore::default();
    for perm in cv.battlefield.iter().filter(|p| p.controller == cv.your_seat) {
        let Some(def) = crabomination::catalog::lookup_by_name(&perm.name) else { continue };
        for sa in &def.static_abilities {
            match sa.effect {
                StaticEffect::IgnoreOpponentsHexproof => out.broad = true,
                StaticEffect::IgnoreOpponentsCreatureHexproof => out.creatures = true,
                _ => {}
            }
        }
    }
    out
}

/// True when `perm` can't be targeted because of plain Shroud (CR 702.18), or,
/// an opponent's, Hexproof (CR 702.11) that the viewer can't ignore. Colour-
/// scoped hexproof variants stay permissive — the server makes the final call.
fn untargetable_by_hexproof_or_shroud(perm: &PermanentView, yours: bool, ignore: HexproofIgnore) -> bool {
    use crabomination::card::{CardType, Keyword};
    if perm.keywords.contains(&Keyword::Shroud) {
        return true;
    }
    if !yours && perm.keywords.contains(&Keyword::Hexproof) && !ignore.broad {
        let is_creature = perm.card_types.contains(&CardType::Creature);
        return !(is_creature && ignore.creatures);
    }
    false
}

/// Does player `p` satisfy `req`, for a spell the viewer casts? `None` when
/// the client can't tell (a predicate reading engine state the view doesn't
/// carry); `And` / `Or` / `Not` propagate that, so `Not(unknown)` stays
/// unknown instead of turning a permissive guess into an exclusion.
///
/// The player arms mirror the engine's `evaluate_requirement_static`. Only
/// `Any` / `Player` / the two controller arms used to be handled, so "target
/// opponent" (`OpponentPlayer` — Duress, Mind Rot, every "target opponent
/// loses N life") enumerated no player at all: the cast said "No legal
/// targets" and never armed, and an "opponent or creature" spell lit only
/// the creatures and refused a click on the opponent.
fn evaluate_player(req: &SelectionRequirement, p: &PlayerView, cv: &ClientView) -> Option<bool> {
    use SelectionRequirement as R;
    let you = cv.your_seat;
    Some(match req {
        R::Any | R::Player => true,
        R::ControlledByYou | R::YouPlayer => p.seat == you,
        // The cast card is the viewer's own.
        R::SourceOwnerPlayer => p.seat == you,
        R::ControlledByOpponent => p.seat != you,
        R::OpponentPlayer => is_opponent(cv, p),
        R::PlayerAttackedYouLastTurn
        | R::PlayerAttackedThisTurn
        | R::PlayerLostLifeThisTurn
        | R::TriggerPlayer
        | R::PlayerDamagedBySourceThisTurn => return None,
        R::OpponentTallyDiffers { .. } => {
            if !is_opponent(cv, p) {
                return Some(false);
            }
            return None;
        }
        R::And(a, b) => match (evaluate_player(a, p, cv), evaluate_player(b, p, cv)) {
            (Some(false), _) | (_, Some(false)) => false,
            (Some(true), Some(true)) => true,
            _ => return None,
        },
        R::Or(a, b) => match (evaluate_player(a, p, cv), evaluate_player(b, p, cv)) {
            (Some(true), _) | (_, Some(true)) => true,
            (Some(false), Some(false)) => false,
            _ => return None,
        },
        R::Not(inner) => !evaluate_player(inner, p, cv)?,
        // Every other predicate is a permanent / card filter; players
        // can't satisfy it.
        _ => false,
    })
}

/// CR 102.2 — an opponent is a player not on your team (the engine's
/// `same_team`). An old snapshot carries team 0 for every seat; read that
/// as free-for-all.
pub(crate) fn is_opponent(cv: &ClientView, p: &PlayerView) -> bool {
    if p.seat == cv.your_seat {
        return false;
    }
    let my_team = cv.players.iter().find(|q| q.seat == cv.your_seat).map(|q| q.team);
    let teams_known = cv.players.iter().any(|q| q.team != 0);
    !teams_known || my_team != Some(p.team)
}

/// The slice of board state a permanent filter can need beyond the permanent
/// itself: the viewer's seat and the colour(s) tied for most common among all
/// permanents (Barrin's Unmaking, Tsabo's Assassin).
#[derive(Clone)]
struct BoardCtx {
    your_seat: usize,
    top_colors: Vec<crabomination::mana::Color>,
}

impl BoardCtx {
    fn new(cv: &ClientView) -> Self {
        let mut tally = std::collections::HashMap::<crabomination::mana::Color, u32>::new();
        for perm in &cv.battlefield {
            let Some(def) = crabomination::catalog::lookup_by_name(&perm.name) else { continue };
            for k in def.printed_colors() {
                *tally.entry(k).or_default() += 1;
            }
        }
        let top = tally.values().copied().max().unwrap_or(0);
        Self {
            your_seat: cv.your_seat,
            top_colors: tally
                .into_iter()
                .filter(|(_, n)| top > 0 && *n == top)
                .map(|(k, _)| k)
                .collect(),
        }
    }
}

/// Is `perm` within `req`? `None` when the client can't tell, which `Not` keeps (as in [`evaluate_player`]).
fn evaluate_permanent(
    req: &SelectionRequirement,
    perm: &PermanentView,
    ctx: &BoardCtx,
) -> Option<bool> {
    let your_seat = ctx.your_seat;
    use crabomination::card::CardType;
    use SelectionRequirement as R;
    Some(match req {
        R::Any | R::Permanent => true,
        // A permanent is never a player, whichever seat the arm names (the
        // engine's "a card is never a player"). These used to reach the
        // permissive catch-all, so "target opponent" ringed every permanent
        // on the table as its legal targets.
        R::Player
        | R::OpponentPlayer
        | R::YouPlayer
        | R::SourceOwnerPlayer
        | R::TriggerPlayer
        | R::PlayerAttackedThisTurn
        | R::PlayerLostLifeThisTurn
        | R::PlayerAttackedYouLastTurn
        | R::PlayerDamagedBySourceThisTurn
        | R::OpponentTallyDiffers { .. } => false,
        R::And(a, b) => match (evaluate_permanent(a, perm, ctx), evaluate_permanent(b, perm, ctx)) {
            (Some(false), _) | (_, Some(false)) => false,
            (Some(true), Some(true)) => true,
            _ => return None,
        },
        R::Or(a, b) => match (evaluate_permanent(a, perm, ctx), evaluate_permanent(b, perm, ctx)) {
            (Some(true), _) | (_, Some(true)) => true,
            (Some(false), Some(false)) => false,
            _ => return None,
        },
        R::Not(inner) => !evaluate_permanent(inner, perm, ctx)?,
        R::ControlledByYou => perm.controller == your_seat,
        R::ControlledByOpponent => perm.controller != your_seat,
        R::Creature => perm.card_types.contains(&CardType::Creature),
        R::Artifact => perm.card_types.contains(&CardType::Artifact),
        R::Enchantment => perm.card_types.contains(&CardType::Enchantment),
        R::Planeswalker => perm.card_types.contains(&CardType::Planeswalker),
        R::Land => perm.card_types.contains(&CardType::Land),
        R::Nonland => !perm.card_types.contains(&CardType::Land),
        R::Noncreature => !perm.card_types.contains(&CardType::Creature),
        R::HasCardType(t) => perm.card_types.contains(t),
        R::Tapped => perm.tapped,
        R::Untapped => !perm.tapped,
        R::IsToken => perm.is_token,
        R::NotToken => !perm.is_token,
        R::HasKeyword(kw) => perm.keywords.contains(kw),
        R::HasToxic => perm.keywords.iter().any(|k| matches!(k, crabomination::card::Keyword::Toxic(_))),
        R::HasModular => perm.keywords.iter().any(|k| matches!(k, crabomination::card::Keyword::Modular(_))),
        R::PowerAtMost(n) => perm.card_types.contains(&CardType::Creature) && perm.power <= *n,
        R::PowerAtLeast(n) => perm.card_types.contains(&CardType::Creature) && perm.power >= *n,
        R::ToughnessAtMost(n) => {
            perm.card_types.contains(&CardType::Creature) && perm.toughness <= *n
        }
        R::ToughnessAtLeast(n) => {
            perm.card_types.contains(&CardType::Creature) && perm.toughness >= *n
        }
        R::WithCounter(k) => perm.counters.iter().any(|(kk, n)| kk == k && *n > 0),
        R::IsAttacking => perm.attacking,
        R::IsBlocking => !perm.blocking_attackers.is_empty(),
        // "target that was dealt damage this turn" (Needle Drop) — precise
        // now that the view carries the flag instead of highlighting all.
        R::DealtDamageThisTurn => perm.dealt_damage_this_turn,
        // The cast card isn't on the battlefield yet, so the source-
        // exclusion check trivially passes.
        R::OtherThanSource => true,
        // Catalog-only predicates (mana cost, colour, supertypes,
        // subtypes, name) need the card definition. Look it up by name
        // when present, fall back to permissive otherwise.
        _ => return evaluate_via_catalog(req, perm, ctx),
    })
}

fn evaluate_via_catalog(
    req: &SelectionRequirement,
    perm: &PermanentView,
    ctx: &BoardCtx,
) -> Option<bool> {
    use SelectionRequirement as R;
    use crabomination::card::Keyword;
    // What the view says a permanent is now comes first: a changeling, a painted or animated one.
    match req {
        R::HasCreatureType(ct) => {
            return Some(perm.creature_subtypes.contains(ct) || perm.keywords.contains(&Keyword::Changeling));
        }
        R::HasColor(c) => return Some(perm.colors.contains(c)),
        R::Multicolored => return Some(perm.colors.len() >= 2),
        R::Colorless => return Some(perm.colors.is_empty()),
        R::Monocolored => return Some(perm.colors.len() == 1),
        R::SharesMostCommonColor => return Some(perm.colors.iter().any(|k| ctx.top_colors.contains(k))),
        _ => {}
    }
    let Some(def) = crabomination::catalog::lookup_by_name(&perm.name) else {
        // Unknown card → don't hide it from the highlight; the server's
        // check_target_legality will still reject the cast if it isn't
        // actually legal.
        return None;
    };
    Some(match req {
        R::HasSupertype(st) => def.supertypes.contains(st),
        // A land of that type by print is one by the engine but under a Blood Moon; any other may have been made one.
        R::HasLandType(lt) if def.subtypes.land_types.contains(lt) => true,
        R::HasLandType(_) => return None,
        R::HasArtifactSubtype(a) => def.subtypes.artifact_subtypes.contains(a),
        R::HasEnchantmentSubtype(e) => def.subtypes.enchantment_subtypes.contains(e),
        R::ManaValueAtMost(n) => def.cost.cmc() <= *n,
        R::ManaValueAtLeast(n) => def.cost.cmc() >= *n,
        R::HasXInCost => def.cost.has_x(),
        R::IsBasicLand => def.is_land() && def
            .supertypes
            .contains(&crabomination::card::Supertype::Basic),
        R::IsSnow => def.is_snow(),
        R::HasName(n) => def.name == n.as_str(),
        // Anything else (HasGreatestManaValueAmongControlled, etc.) is
        // server-evaluated; default to permissive and let the server
        // reject if needed.
        _ => return None,
    })
}

/// Does this filter admit a spell on the stack? The client can't re-run the
/// engine's stack-aware predicates, so this stays deliberately narrow:
/// only a filter that explicitly names the stack lights stack items up.
fn filter_can_match_spell(filter: &SelectionRequirement) -> bool {
    match filter {
        SelectionRequirement::IsSpellOnStack => true,
        SelectionRequirement::And(a, b) | SelectionRequirement::Or(a, b) => {
            filter_can_match_spell(a) || filter_can_match_spell(b)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;

    /// "Target opponent" (Duress's `OpponentPlayer`) enumerates the opponent
    /// and nothing else. The evaluator didn't know the predicate: no player
    /// was legal (the opponent's panel stayed dark and a click on it was
    /// refused) while every permanent on the table fell through to the
    /// permissive catch-all and was ringed as a target.
    #[test]
    fn target_opponent_enumerates_the_opponent_and_no_permanent() {
        let mut g = crabomination::game::two_player_game();
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let cv = crabomination::server::view::project(&g, 0);
        let legal = enumerate_for_cast(&cv, "Duress", None).expect("Duress is in the catalog");
        assert_eq!(legal.players, HashSet::from([1]));
        assert!(legal.permanents.is_empty(), "a permanent is never a player: {:?}", legal.permanents);

        // "Any target" still takes both players and the creatures.
        let legal = enumerate_for_cast(&cv, "Lightning Bolt", None).expect("in the catalog");
        assert_eq!(legal.players, HashSet::from([0, 1]));
        assert_eq!(legal.permanents.len(), 2);
    }

    /// CR 702.18 — your own shrouded creature is no target, and a filter the client can't judge hides nothing,
    /// under a "non-" too: a click off the rings is refused.
    #[test]
    fn what_the_client_cannot_judge_stays_lit() {
        use crabomination::card::{CardDefinition, Keyword, SelectionRequirement as R};
        let mut g = crabomination::game::two_player_game();
        g.add_card_to_battlefield(0, CardDefinition { keywords: vec![Keyword::Shroud], ..catalog::grizzly_bears() });
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let cv = crabomination::server::view::project(&g, 0);
        assert_eq!(enumerate_for_cast(&cv, "Lightning Bolt", None).unwrap().permanents, HashSet::from([bear]));
        let (perm, board) = (cv.battlefield.iter().find(|p| p.id == bear).unwrap(), BoardCtx::new(&cv));
        let unknown = R::HasGreatestPowerAmongAllCreatures;
        assert_eq!(evaluate_permanent(&unknown, perm, &board), None);
        assert_eq!(evaluate_permanent(&R::Not(std::sync::Arc::new(unknown.clone())), perm, &board), None);
        assert_eq!(evaluate_permanent(&R::Land.and(R::Not(std::sync::Arc::new(unknown))), perm, &board), Some(false));
    }

    /// Greaves and a planeswalker being aimed have the engine's legal set, and words for the hint.
    #[test]
    fn an_ability_being_aimed_rings_its_targets() {
        let mut g = crabomination::game::two_player_game();
        g.step = crabomination::game::TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        let greaves = g.add_card_to_battlefield(0, catalog::lightning_greaves());
        let jace = g.add_card_to_battlefield(0, catalog::jace_the_mind_sculptor());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let cv = crabomination::server::view::project(&g, 0);
        let mut aiming = crate::game::TargetingState { active: true, pending_equip_source: Some(greaves), ..Default::default() };
        let legal = of_the_aimed(&cv, &aiming).expect("equips");
        assert_eq!((legal.permanents, legal.source_name.as_str()), (HashSet::from([bear]), "Lightning Greaves"));
        aiming.pending_equip_source = None;
        (aiming.pending_ability_source, aiming.pending_ability_index) = (Some(jace), Some(2));
        aiming.pending_ability_is_loyalty = true;
        assert_eq!(of_the_aimed(&cv, &aiming).expect("bounces").permanents, HashSet::from([bear, theirs]));
    }

    /// CR 702.33 — a kicked cast is judged by its kicked half, and a commander's by its own.
    #[test]
    fn a_cast_that_is_not_plain_rings_its_targets() {
        let mut g = crabomination::game::two_player_game();
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
        let asunder = g.add_card_to_hand(0, catalog::tear_asunder());
        let cv = crabomination::server::view::project(&g, 0);
        let mut aiming = crate::game::TargetingState { active: true, pending_card_id: Some(asunder), ..Default::default() };
        assert_eq!(of_the_cast(&cv, &aiming).unwrap().permanents, HashSet::from([ring]));
        aiming.pending_kicked = true;
        assert_eq!(of_the_cast(&cv, &aiming).unwrap().permanents, HashSet::from([bear, ring]));
        aiming.pending_gift = true;
        assert!(of_the_cast(&cv, &aiming).is_none());
    }
}
