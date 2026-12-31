//! Pods: abilities whose worth no score sees, bought with mana (or a tap) nothing else wants. A census of 60 four-seat
//! groups never saw one activated:
//! - after combat: venture (Dungeon Descent), earthbend (Ba Sing Se), a tutor to the top (Varragoth), an untap that puts
//!   an attacker back on guard (Thousand-Year Elixir, Minamo, Saryth);
//! - there and in the end step before the seat's turn: a look at as many cards as it has artifacts to tap (Glacian),
//!   Mystic Forge's exile of a top card it can't play, life paid under "whenever you lose life, draw" (Vilis), a permanent
//!   that draws as it leaves and does nothing by staying (Cryogen Relic); in that end step energy (Bespoke Battlewagon) and
//!   the milling of a library that is nearly gone (Ambassador Laquatus);
//! - once blocks are in: "when this deals combat damage to a player" for an attacker that got through (Vorpal Sword, Herd
//!   Heirloom), and what may be activated only while attacking (Glint-Horn Buccaneer).
//!
//! Commander games only, so two-player play is unchanged.

use crate::card::{CardInstance, SelectionRequirement as R};
use crate::effect::{ActivatedAbility, Effect, EventKind, LibraryPosition, PlayerRef, Predicate, Selector, StaticEffect, ZoneDest};
use crate::game::GameState;
use crate::game::types::{AttackTarget, GameAction, Target, TurnStep};

use super::bot::{EvalWeights, mana_upper_bound, settle_to_quiescence};

/// Life below which none is paid for cards.
const SAFE_LIFE: i32 = 15;
/// A library worth emptying.
const THIN_LIBRARY: usize = 30;
/// Lands to have before one is made a creature.
const LANDS_TO_BEND: usize = 5;

fn act(c: &CardInstance, ability_index: usize, target: Option<Target>, x_value: Option<u32>) -> GameAction {
    GameAction::ActivateAbility { card_id: c.id, ability_index, target, additional_targets: Vec::new(), x_value, mode: None }
}

/// Costs beyond mana, a tap and life.
fn costs_a_card(ab: &ActivatedAbility) -> bool {
    ab.sac_cost
        || ab.sac_other_filter.is_some()
        || ab.discard_cost.is_some()
        || ab.exile_self_cost
        || ab.remove_counter_cost.is_some()
        || ab.return_self_cost
        || ab.from_hand
        || ab.from_graveyard
}

/// "Search [your] library for a card, then shuffle and put that card on top"; whether the player is a target.
fn tutors_to_top(e: &Effect) -> Option<bool> {
    let to_top = |e: &Effect| {
        matches!(e, Effect::Search { to: ZoneDest::Library { pos: LibraryPosition::Top, .. }, who: PlayerRef::You | PlayerRef::Target(0), .. })
    };
    match e {
        Effect::TargetPlayerThen { then, .. } if to_top(then) => Some(true),
        Effect::MayDo { body, .. } if to_top(body) => Some(false),
        e if to_top(e) => Some(false),
        _ => None,
    }
}

/// `pred` over the abilities of `seat`'s permanents that it has the mana and the tap for.
fn first_ability(
    state: &GameState,
    seat: usize,
    mut pred: impl FnMut(&CardInstance, usize, &ActivatedAbility) -> Option<GameAction>,
) -> Option<GameAction> {
    let mut budget: Option<u32> = None;
    state.battlefield.iter().filter(|c| c.controller == seat && !c.face_down).find_map(|c| {
        c.definition.activated_abilities.iter().enumerate().find_map(|(i, ab)| {
            if ab.tap_cost && c.tapped {
                return None;
            }
            let action = pred(c, i, ab)?;
            let cost = ab.mana_cost.cmc();
            (cost == 0 || cost <= *budget.get_or_insert_with(|| mana_upper_bound(state, seat))).then_some(action)
        })
    })
}

/// After combat, or in the end step before `seat`'s turn.
pub(super) fn pick_idle_value(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty() || !state.stack.is_empty() {
        return None;
    }
    let after_combat = state.step == TurnStep::PostCombatMain && state.on_active_team(seat);
    if !after_combat && !(state.step == TurnStep::End && !state.on_active_team(seat) && state.takes_the_next_turn(seat)) {
        return None;
    }
    if after_combat && let Some(a) = pick_guard_untap(state, seat) {
        return Some(a);
    }
    first_ability(state, seat, |c, i, ab| {
        let action = match &ab.effect {
            Effect::Venture if !costs_a_card(ab) => act(c, i, None, None),
            Effect::Earthbend { .. } if after_combat && !costs_a_card(ab) => {
                if state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count() < LANDS_TO_BEND {
                    return None;
                }
                act(c, i, Some(state.auto_target_for_effect(&ab.effect, seat)?), None)
            }
            e if !costs_a_card(ab) && tutors_to_top(e).is_some() => {
                act(c, i, tutors_to_top(e)?.then_some(Target::Player(seat)), None)
            }
            Effect::LookPickToHand(_) if ab.tap_n_x => {
                let (filter, _) = ab.tap_n_filter.as_ref()?;
                let fits = |p: &&CardInstance| {
                    p.controller == seat
                        && !p.tapped
                        && p.id != c.id
                        && state.evaluate_requirement_static(filter, &Target::Permanent(p.id), seat, Some(c.id))
                };
                let n = state.battlefield.iter().filter(fits).count().min(state.players[seat].library.len().saturating_sub(5));
                if n < 2 {
                    return None;
                }
                act(c, i, None, Some(n as u32))
            }
            Effect::ExileTopOfLibrary { who: Selector::You, link_to_source: false, .. }
                if plays_off_the_top(state, c) && state.players[seat].life > SAFE_LIFE =>
            {
                let top = state.players[seat].library.first()?;
                if state.library_top_playable(seat, top.id) || state.players[seat].library.len() < 20 {
                    return None;
                }
                act(c, i, None, None)
            }
            // Mindslaver, on whoever has the most to throw away.
            Effect::ControlPlayerNextTurn { who: PlayerRef::Target(0) } => {
                let power = |q: usize| {
                    let theirs = state.battlefield.iter().filter(|c| c.controller == q && c.definition.is_creature());
                    theirs.map(|c| c.power().max(0)).fold(0i32, |a, b| a.saturating_add(b))
                };
                let foes = (0..state.players.len()).filter(|&q| !state.same_team(q, seat) && state.players[q].is_alive());
                act(c, i, Some(Target::Player(foes.max_by_key(|&q| (power(q), std::cmp::Reverse(q)))?)), None)
            }
            // Energy keeps; the tap doesn't.
            Effect::AddEnergy(_) if ab.tap_cost && !after_combat && !costs_a_card(ab) && ab.energy_cost == 0 => act(c, i, None, None),
            // A library nearly gone is a player nearly out.
            Effect::Mill { who: Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } | Selector::Player(PlayerRef::Target(0)), .. }
                if !after_combat && !costs_a_card(ab) && ab.life_cost == 0 && (ab.tap_cost || ab.mana_cost.cmc() > 0) =>
            {
                let thin = (0..state.players.len())
                    .filter(|&q| !state.same_team(q, seat) && state.players[q].is_alive())
                    .min_by_key(|&q| state.players[q].library.len())
                    .filter(|&q| state.players[q].library.len() <= THIN_LIBRARY)?;
                act(c, i, Some(Target::Player(thin)), None)
            }
            // Life for spare mana, which the score stops counting well short of a Commander total (Kenrith, Senate Guildmage).
            Effect::GainLife { who, .. } if !after_combat && super::end_step_ping::costs_only_mana(ab) => {
                let target = match who {
                    Selector::You | Selector::Player(PlayerRef::You) => None,
                    Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } | Selector::Player(PlayerRef::Target(0)) => Some(Target::Player(seat)),
                    _ => return None,
                };
                act(c, i, target, None)
            }
            _ if ab.life_cost > 0 && draws_off_life_loss(state, seat) && !costs_a_card(ab) => {
                if state.players[seat].life - (ab.life_cost as i32) < SAFE_LIFE {
                    return None;
                }
                let target = if ab.effect.requires_target() {
                    Some(state.auto_target_for_effect(&ab.effect, seat)?)
                } else {
                    None
                };
                return draws(state, seat, act(c, i, target, None), ab.life_cost as usize, w);
            }
            _ if ab.sac_cost && ab.sac_other_filter.is_none() && idles(c) => {
                return draws(state, seat, act(c, i, None, None), 1, w);
            }
            _ => return None,
        };
        state.would_accept(action.clone()).then_some(action)
    })
}

/// "You may cast [spells] from the top of your library."
fn plays_off_the_top(state: &GameState, c: &CardInstance) -> bool {
    state
        .live_statics(c)
        .iter()
        .filter_map(|s| state.active_static(&s.effect, c))
        .any(|e| matches!(e, StaticEffect::PlayFromLibraryTop { .. }))
}

fn draws_off_life_loss(state: &GameState, seat: usize) -> bool {
    state.battlefield.iter().filter(|c| c.controller == seat).any(|c| {
        c.definition.triggered_abilities.iter().any(|t| {
            t.event.kind == EventKind::LifeLost && t.effect.any_nested(&|e| matches!(e, Effect::Draw { .. }))
        })
    })
}

/// Neither a creature nor a land, with no other ability and nothing static: all it still has is what it does as it goes.
fn idles(c: &CardInstance) -> bool {
    let d = &c.definition;
    let going = |k: &EventKind| matches!(k, EventKind::PermanentLeavesBattlefield | EventKind::PermanentDied);
    !d.is_creature()
        && !d.is_land()
        && d.static_abilities.is_empty()
        && d.equipped_bonus.is_none()
        && d.activated_abilities.len() == 1
        && d.triggered_abilities.iter().any(|t| going(&t.event.kind))
        && d.triggered_abilities.iter().all(|t| going(&t.event.kind) || t.event.kind == EventKind::EntersBattlefield)
}

/// `action`, if it leaves `seat` at least `n` cards up.
fn draws(state: &GameState, seat: usize, action: GameAction, n: usize, w: &EvalWeights) -> Option<GameAction> {
    let before = state.players[seat].hand.len();
    if state.players[seat].library.len() < 10 + n || !state.would_accept(action.clone()) {
        return None;
    }
    let after = settle_to_quiescence(state, &action, None, w)?;
    (after.players[seat].hand.len() >= before + n).then_some(action)
}

/// "Untap target creature", for the biggest one that attacked: a blocker again on the way round the table.
fn pick_guard_untap(state: &GameState, seat: usize) -> Option<GameAction> {
    let mut spent: Vec<(i32, crate::card::CardId)> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.tapped && state.computed_is_creature(c))
        .filter_map(|c| state.computed_permanent(c.id).map(|cp| (cp.power.saturating_add(cp.toughness), c.id)))
        .collect();
    let threatened = state.battlefield.iter().any(|c| !state.same_team(c.controller, seat) && state.computed_is_creature(c));
    if spent.is_empty() || !threatened {
        return None;
    }
    spent.sort_by_key(|&(size, id)| (std::cmp::Reverse(size), id));
    first_ability(state, seat, |c, i, ab| {
        let untaps = matches!(&ab.effect, Effect::Untap { what: Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. }, .. });
        if !untaps || costs_a_card(ab) || ab.life_cost > 0 || ab.mana_cost.cmc() == 0 && !ab.tap_cost {
            return None;
        }
        // One that taps itself for this must be the smaller loss.
        let own = if ab.tap_cost && state.computed_is_creature(c) { c.power().saturating_add(c.toughness()) } else { 0 };
        spent.iter().filter(|&&(size, id)| size > own && id != c.id).find_map(|&(_, id)| {
            let action = act(c, i, Some(Target::Permanent(id)), None);
            state.would_accept(action.clone()).then_some(action)
        })
    })
}

/// Once blocks are in.
pub(super) fn pick_through_damage(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty()
        || !state.stack.is_empty()
        || state.step != TurnStep::DeclareBlockers
        || !state.on_active_team(seat)
    {
        return None;
    }
    let through: Vec<crate::card::CardId> = state
        .attacking
        .iter()
        .filter(|a| !state.blocked_attackers.contains(&a.attacker) && matches!(a.target, AttackTarget::Player(_)))
        .map(|a| a.attacker)
        .filter(|&id| state.battlefield_find(id).is_some_and(|c| c.controller == seat && c.power() > 0))
        .collect();
    first_ability(state, seat, |c, i, ab| {
        if ab.sac_cost || ab.sac_other_filter.is_some() {
            return None;
        }
        if matches!(&ab.condition, Some(Predicate::EntityMatches { what: Selector::This, filter: R::IsAttacking })) {
            let action = act(c, i, None, None);
            if ab.effect.requires_target() || !state.would_accept(action.clone()) {
                return None;
            }
            // A card for a card and a bit of damage.
            let after = settle_to_quiescence(state, &action, None, w)?;
            let life = |g: &GameState| (0..g.players.len()).filter(|&q| !g.same_team(q, seat)).map(|q| g.players[q].life).sum::<i32>();
            let even = after.players[seat].hand.len() >= state.players[seat].hand.len();
            return (even && life(&after) < life(state)).then_some(action);
        }
        let mut whom: Option<&Selector> = None;
        ab.effect.any_nested(&|e| {
            matches!(e, Effect::GrantTriggeredAbility { trigger, .. } if trigger.event.kind == EventKind::DealsCombatDamageToPlayer)
        })
        .then(|| whom = grantee(&ab.effect))?;
        let aims: Vec<Option<Target>> = match whom? {
            Selector::This if through.iter().any(|&t| t == c.id || c.attached_to == Some(t)) => vec![None],
            Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } => {
                through.iter().map(|&t| Some(Target::Permanent(t))).collect()
            }
            _ => return None,
        };
        aims.into_iter().map(|t| act(c, i, t, None)).find(|a| state.would_accept(a.clone()))
    })
}

fn grantee(e: &Effect) -> Option<&Selector> {
    match e {
        Effect::GrantTriggeredAbility { what, .. } => Some(what),
        Effect::Seq(v) => v.iter().find_map(grantee),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CardDefinition, CardId};
    use crate::catalog;
    use crate::mana::Color;
    use crate::server::bot::{Bot, HeuristicBot};

    fn pod(step: TurnStep) -> GameState {
        let mut g = crate::game::multi_player_game(3);
        // Nothing here pays for {C}{C}.
        g.seat_commanders(0, vec![catalog::kozilek_the_great_distortion()]);
        g.active_player_idx = if step == TurnStep::End { 2 } else { 0 };
        g.step = step;
        g.priority.player_with_priority = 0;
        for _ in 0..30 {
            g.add_card_to_library(0, catalog::island());
        }
        for c in Color::ALL {
            g.players[0].mana_pool.add(c, 3);
        }
        g
    }

    fn put(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
        let id = g.add_card_to_battlefield(seat, def);
        g.clear_sickness(id);
        if let Some(c) = g.battlefield_find_mut(id) {
            c.tapped = false;
        }
        id
    }

    fn uses(g: &GameState, id: CardId) -> bool {
        matches!(HeuristicBot::new().next_action(g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == id)
    }

    #[test]
    fn idle_mana_goes_into_what_no_score_sees() {
        let mut g = pod(TurnStep::PostCombatMain);
        put(&mut g, 0, catalog::isamaru_hound_of_konda());
        let id = put(&mut g, 0, catalog::dungeon_descent());
        assert!(uses(&g, id), "Dungeon Descent");
        let mut g = pod(TurnStep::PostCombatMain);
        let id = put(&mut g, 0, catalog::ba_sing_se());
        assert!(!uses(&g, id), "too few lands");
        for _ in 0..5 {
            put(&mut g, 0, catalog::forest());
        }
        assert!(uses(&g, id), "Ba Sing Se");
        let mut g = pod(TurnStep::End);
        let id = put(&mut g, 0, catalog::glacian_powerstone_engineer());
        put(&mut g, 0, catalog::memnite());
        assert!(!uses(&g, id), "one card isn't worth a tap");
        put(&mut g, 0, catalog::memnite());
        assert!(uses(&g, id), "Glacian");
        for def in [catalog::senate_guildmage(), catalog::kenrith_the_returned_king()] {
            let name = def.name;
            let mut g = pod(TurnStep::End);
            let id = put(&mut g, 0, def);
            assert!(uses(&g, id), "{name}");
        }
        let mut g = pod(TurnStep::PostCombatMain);
        let id = put(&mut g, 0, catalog::mindslaver());
        put(&mut g, 2, catalog::craw_wurm());
        let act = HeuristicBot::new().next_action(&g, 0);
        let theirs = matches!(act, Some(GameAction::ActivateAbility { card_id, target: Some(Target::Player(2)), .. }) if card_id == id);
        assert!(theirs, "Mindslaver: {act:?}");
        for def in [catalog::cryogen_relic(), catalog::vilis_broker_of_blood(), catalog::mystic_forge()] {
            let name = def.name;
            let mut g = pod(TurnStep::End);
            let id = put(&mut g, 0, def);
            put(&mut g, 1, catalog::craw_wurm());
            assert!(uses(&g, id), "{name}");
            if name != "Cryogen Relic" {
                g.players[0].life = 10;
                assert!(!uses(&g, id), "{name} at 10 life");
            }
        }
    }

    /// The biggest attacker gets up again as a blocker; with nobody to block, nothing is spent.
    #[test]
    fn an_attacker_is_untapped_for_the_way_round() {
        for def in [catalog::thousand_year_elixir(), catalog::saryth_the_vipers_fang()] {
            let mut g = pod(TurnStep::PostCombatMain);
            let id = put(&mut g, 0, def);
            let wurm = put(&mut g, 0, catalog::craw_wurm());
            g.battlefield_find_mut(wurm).unwrap().tapped = true;
            assert!(pick_idle_value(&g, 0, &EvalWeights::default()).is_none());
            put(&mut g, 1, catalog::grizzly_bears());
            let got = pick_idle_value(&g, 0, &EvalWeights::default());
            assert!(
                matches!(got, Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. }) if card_id == id && t == wurm),
                "{got:?}"
            );
        }
    }

    /// `attacker` swings at seat 1 and nobody blocks.
    fn unblocked(g: &mut GameState, attacker: CardId) {
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let swing = vec![crate::game::types::Attack { attacker, target: AttackTarget::Player(1) }];
        g.perform_action(GameAction::DeclareAttackers(swing)).unwrap();
        crate::game::drain_stack(g);
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let _ = g.perform_action(GameAction::DeclareBlockers(vec![]));
        assert!(g.blockers_declared());
        g.priority.player_with_priority = 0;
        for c in Color::ALL {
            g.players[0].mana_pool.add(c, 3);
        }
    }

    #[test]
    fn what_got_through_is_made_to_count() {
        for held in [false, true] {
            let mut g = pod(TurnStep::PreCombatMain);
            let sword = put(&mut g, 0, catalog::vorpal_sword());
            let wurm = put(&mut g, 0, catalog::craw_wurm());
            if held {
                g.battlefield_find_mut(sword).unwrap().attached_to = Some(wurm);
            }
            unblocked(&mut g, wurm);
            assert_eq!(uses(&g, sword), held, "Vorpal Sword");
        }
        let mut g = pod(TurnStep::PreCombatMain);
        let herd = put(&mut g, 0, catalog::herd_heirloom());
        let wurm = put(&mut g, 0, catalog::craw_wurm());
        unblocked(&mut g, wurm);
        assert!(uses(&g, herd), "Herd Heirloom");
        for held in [false, true] {
            let mut g = pod(TurnStep::PreCombatMain);
            let goblin = put(&mut g, 0, catalog::glint_horn_buccaneer());
            if held {
                g.add_card_to_hand(0, catalog::island());
            }
            unblocked(&mut g, goblin);
            assert_eq!(uses(&g, goblin), held, "Glint-Horn Buccaneer");
        }
    }

    #[test]
    fn varragoth_finds_a_card_after_attacking() {
        let mut g = pod(TurnStep::PreCombatMain);
        let id = put(&mut g, 0, catalog::varragoth_bloodsky_sire());
        g.step = TurnStep::DeclareAttackers;
        let swing = vec![crate::game::types::Attack { attacker: id, target: AttackTarget::Player(1) }];
        g.perform_action(GameAction::DeclareAttackers(swing)).unwrap();
        while g.step != TurnStep::PostCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(Color::Black, 2);
        assert!(uses(&g, id));
    }
}
