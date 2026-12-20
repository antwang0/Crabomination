//! Experimental action-conditioned network inputs. Kept separate from V9's
//! fixed checkpoint and shard shapes. No rollout results enter these features.
use super::{bot, encode, net_eval::vocab};
use crate::{
    card::CardId,
    game::{GameAction, GameState, Target},
    mana::{Color, ManaSymbol},
};
use serde_json::{Value, json};

/// Sparse V9 objects retain group and vocabulary identity for later training.
pub fn position(g: &GameState, seat: usize) -> Value {
    let state = encode::encode_state(g, seat, vocab());
    let groups: Vec<_> = state
        .groups()
        .map(|group| {
            group
                .iter()
                .map(|o| {
                    let nonzero: Vec<_> = o
                        .feats
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| **v != 0.)
                        .collect();
                    json!([o.card, nonzero])
                })
                .collect::<Vec<_>>()
        })
        .collect();
    json!({"global":state.global.as_slice(),"groups":groups,
        "width":crabomination_nn::OBJ_FEATS})
}

fn counts(sources: &[[bool; 5]]) -> [usize; 5] {
    std::array::from_fn(|i| sources.iter().filter(|s| s[i]).count())
}

/// Fixed-order WUBRG masks. For future access count printed lands once each.
/// This is an untap projection, with no assumption about the next draw.
fn refreshed_lands(g: &GameState, seat: usize) -> Vec<[bool; 5]> {
    g.battlefield
        .iter()
        .filter(|c| c.controller == seat && c.definition.is_land())
        .map(|c| {
            let set = bot::land_color_output(&c.definition);
            Color::ALL.map(|color| set.contains(color))
        })
        .collect()
}

pub fn action_features(g: &GameState, seat: usize, a: &GameAction, exile: Option<CardId>) -> Value {
    let (kind, source, target) = match a {
        GameAction::PlayLand(id) => ("land", Some(*id), None),
        GameAction::PassPriority => ("pass", None, None),
        GameAction::CastPrepareSpell { creature_id, .. } => ("prepare", Some(*creature_id), None),
        GameAction::CastFlashback {
            card_id, target, ..
        } => ("flashback", Some(*card_id), target.as_ref()),
        GameAction::CastSpell {
            card_id, target, ..
        } => ("spell", Some(*card_id), target.as_ref()),
        GameAction::ActivateAbility {
            card_id, target, ..
        } => ("activate", Some(*card_id), target.as_ref()),
        _ => ("other", None, None),
    };
    let mut after;
    let board = if let GameAction::PlayLand(_) = a {
        after = g.clone();
        after.perform_action(a.clone()).expect("legal land arm");
        &after
    } else {
        g
    };
    let pl = &board.players[seat];
    let sources = board.untapped_mana_colors(seat);
    let lands = refreshed_lands(board, seat);
    let cover = encode::source_cover(&sources);
    let future = encode::source_cover(&lands);
    let cast = board.castable_hand_cards(seat);
    let mut now = vec![];
    let mut next = vec![];
    let mut stranded = 0f32;
    let mut missing = [0u32; 5];
    let mut fixing = 0;
    let mut live_fixing = 0;
    for c in pl.hand.iter().filter(|c| !c.definition.is_land()) {
        let d = &c.definition;
        let live = cast.contains(&c.id);
        if live {
            now.push(d.name);
        }
        if crate::recommend::is_fixing_card(d) {
            fixing += 1;
            live_fixing += i32::from(live);
        }
        if encode::affordable_covered(&d.cost, lands.len() as u32, &future) {
            next.push(d.name);
        } else {
            stranded += crate::card_ratings::FRA_SIM_VALUE
                .iter()
                .find(|(n, _)| *n == d.name)
                .map_or(0., |(_, v)| v.max(0.));
        }
        for (i, color) in Color::ALL.into_iter().enumerate() {
            let demand = d
                .cost
                .symbols
                .iter()
                .filter(|s| matches!(s,ManaSymbol::Colored(x) if *x==color))
                .count() as u32;
            missing[i] += demand.saturating_sub(cover[1 << i]);
        }
    }
    let template = board.affordance_probe_template();
    let gy_cast = board.castable_graveyard_on(&template, seat);
    let gy_activate = board.activatable_graveyard_on(&template, seat);
    let yard = &pl.graveyard;
    let creatures: Vec<_> = yard.iter().filter(|c| c.definition.is_creature()).collect();
    let target_id = match target {
        Some(Target::Permanent(id)) => Some(*id),
        _ => None,
    };
    let victim = target_id.and_then(|id| yard.iter().find(|c| c.id == id));
    let effect = match a {
        GameAction::CastPrepareSpell { creature_id, .. } => g
            .battlefield_find(*creature_id)
            .and_then(|c| c.definition.prepare_spell.as_ref())
            .map(|p| &p.effect),
        GameAction::CastFlashback { card_id, .. } => {
            g.find_card_anywhere(*card_id).map(|c| &c.definition.effect)
        }
        _ => bot::action_effect(g, seat, a),
    };
    let mills = effect.map_or(0, |e| bot::own_mills(g, seat, a, e));
    let draws = effect.map_or(0, bot::own_draws);
    let card = |id: Option<CardId>| {
        id.and_then(|i| g.find_card_anywhere(i))
            .map(|c| vocab().index_of(c.definition.name))
            .unwrap_or(0)
    };
    let played = source.and_then(|id| board.battlefield_find(id));
    let mut payment = exile;
    let mut eligible = 0;
    if let GameAction::ActivateAbility {
        card_id,
        ability_index,
        ..
    } = a
        && let Some(c) = g.find_card_anywhere(*card_id)
        && let Some((filter, 1)) =
            &c.definition.activated_abilities[*ability_index].exile_other_filter
    {
        let ids: Vec<_> = yard
            .iter()
            .filter(|c| c.id != *card_id && g.evaluate_requirement_on_card(filter, c, seat))
            .map(|c| c.id)
            .collect();
        eligible = ids.len();
        payment = payment.or_else(|| g.auto_pick_lowest_cmc_gy(seat, &ids, 1).first().copied());
    }
    let paid = payment.and_then(|id| yard.iter().find(|c| c.id == id));
    json!({
        "kind":kind,"source":card(source),"target":card(target_id),"payment":card(payment),
        "tapped":kind=="land" && played.is_some_and(|c|c.tapped),
        "untapped":sources.len(),"available":counts(&sources),"refreshed":counts(&lands),
        "missing":missing,"fixing":fixing,"live_fixing":live_fixing,
        "now":now,"next":next,"stranded":stranded,
        "flashback":yard.iter().filter(|c|c.definition.has_flashback().is_some()).count(),
        "yard_cast":gy_cast.len(),"yard_activate":gy_activate.len(),
        "creatures":creatures.len(),"best_creature_mv":creatures.iter().map(|c|c.definition.cost.cmc()).max().unwrap_or(0),
        "yard_target_mv":victim.map_or(0,|c|c.definition.cost.cmc()),
        "exile_options":eligible,"payment_mv":paid.map_or(0,|c|c.definition.cost.cmc()),
        "payment_live":payment.is_some_and(|id|gy_cast.contains(&id)||gy_activate.iter().any(|(x,_)|*x==id)),
        "mill":mills,"draw":draws,"library":pl.library.len(),
        "draws_left":pl.library.len() as i64-i64::from(mills)-i64::from(draws)
    })
}
