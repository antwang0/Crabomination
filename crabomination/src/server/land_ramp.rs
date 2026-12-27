//! Pods only: "search your library for a land and put it onto the
//! battlefield" activations — Sakura-Tribe Elder, Burnished Hart, Myriad
//! Landscape, Fertilid. The material eval prices a 1/1 above a tapped basic,
//! so the sacrifice pickers never took them (a 3/4/6-seat census: 10 to 25
//! decks each, never activated). A land is permanent mana; take the fetch in
//! the generic sink's windows unless it sacrifices a real threat.
//!
//! Two seats never reach it, so the two-player bench pool is untouched.

use crate::card::{CardInstance, SelectionRequirement as R};
use crate::effect::{ActivatedAbility, Effect, PlayerRef, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameAction, TurnStep};

/// Above this many lands another one isn't worth a card or a body.
const ENOUGH_LANDS: usize = 12;

/// The land filters of `effect`'s "search your library, put it onto your
/// battlefield" steps (one per `Search`); empty when it isn't a land fetch.
fn land_fetches(effect: &Effect) -> Vec<&R> {
    fetches_to(effect, false)
}

/// [`land_fetches`], or with `hand` the ones that put the land into hand as well (Weathered Wayfarer).
fn fetches_to(effect: &Effect, hand: bool) -> Vec<&R> {
    match effect {
        Effect::Search {
            who: PlayerRef::You,
            filter,
            to: ZoneDest::Battlefield { controller: PlayerRef::You, .. },
        } if names_land(filter) => vec![filter],
        Effect::Search { who: PlayerRef::You, filter, to: ZoneDest::Hand(PlayerRef::You) } if hand && names_land(filter) => {
            vec![filter]
        }
        Effect::OneSearch { body, .. } | Effect::MayDo { body, .. } => fetches_to(body, hand),
        // Either way it is a land (Scholar of New Horizons).
        Effect::If { then: a, else_: b, .. } | Effect::MayDoElse { body: a, else_: b, .. } => {
            let (a, b) = (fetches_to(a, hand), fetches_to(b, hand));
            if a.is_empty() || b.is_empty() { Vec::new() } else { a }
        }
        Effect::Seq(steps) => {
            let all: Vec<Vec<&R>> = steps.iter().map(|s| fetches_to(s, hand)).collect();
            if steps.iter().zip(&all).any(|(s, f)| f.is_empty() && !rides_along(s)) {
                Vec::new()
            } else {
                all.into_iter().flatten().collect()
            }
        }
        _ => Vec::new(),
    }
}

/// A step that costs nothing beside the search: Fabled Passage's untap, a few life.
fn rides_along(step: &Effect) -> bool {
    match step {
        Effect::Noop | Effect::Untap { .. } | Effect::GainLife { .. } | Effect::Scry { .. } | Effect::Surveil { .. } => true,
        Effect::If { then, else_, .. } => rides_along(then) && rides_along(else_),
        _ => false,
    }
}

fn names_land(r: &R) -> bool {
    match r {
        R::Land | R::IsBasicLand | R::HasLandType(_) => true,
        R::And(a, b) => names_land(a) || names_land(b),
        R::Or(a, b) => names_land(a) && names_land(b),
        _ => false,
    }
}

/// Would activating `ab` of `card` give up something worth keeping? Printed
/// power: an anthem pumps every body alike, so a pumped Burnished Hart is
/// still the ramp piece it was built as.
fn costs_a_threat(state: &GameState, card: &CardInstance, ab: &ActivatedAbility) -> bool {
    ab.sac_cost && state.computed_is_creature(card) && card.definition.power >= 3
}

pub(super) fn pick_land_ramp(state: &GameState, seat: usize) -> Option<GameAction> {
    let window = match state.step {
        TurnStep::PostCombatMain => state.on_active_team(seat),
        TurnStep::End => {
            state.takes_the_next_turn(seat)
        }
        _ => false,
    };
    if state.players.len() <= 2 || !state.stack.is_empty() || !window {
        return None;
    }
    fetch_lands(state, seat, true, |_, _| true)
}

/// Duels, under [`RF_LAND_FIX`](super::bot::RF_LAND_FIX): a land that
/// fetches for free (Evolving Wilds, Terramorphic Expanse) is cracked when a
/// basic in the library makes a colour the hand needs and nothing we control
/// makes ([`missing_colors`](super::bot::missing_colors), so `color_fixing`
/// must be on too); the fetch's pick takes the unmet colour. The material
/// eval never prices an untapped land under a tapped basic, so no duel path
/// cracked one: blunder set v8's four-colour fetch items (2026-12-09).
pub(super) fn pick_land_fix(state: &GameState, seat: usize, w: &super::bot::EvalWeights) -> Option<GameAction> {
    let window = match state.step {
        TurnStep::PostCombatMain => state.on_active_team(seat),
        TurnStep::End => !state.on_active_team(seat),
        _ => false,
    };
    if w.rating_fixes & super::bot::RF_LAND_FIX == 0 || state.players.len() != 2 || !state.stack.is_empty() || !window {
        return None;
    }
    let missing = super::bot::missing_colors(state, seat, None);
    if missing.is_empty() {
        return None;
    }
    let library = &state.players[seat].library;
    for card in state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land() && !c.tapped) {
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            let fetches = land_fetches(&ab.effect);
            if fetches.is_empty() || ab.mana_cost.cmc() > 0 || ab.from_hand || ab.from_graveyard {
                continue;
            }
            let fixes = |c: &CardInstance| {
                super::bot::land_color_output(&c.definition).0 & missing.0 != 0
            };
            if !fetches.iter().any(|f| library.iter().any(|c| fixes(c) && state.evaluate_requirement_on_card(f, c, seat))) {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.accept(action.clone()).is_some() {
                return Some(action);
            }
        }
    }
    None
}

/// A land whose fetch costs mana (Myriad Landscape's {2}, Krosan Verge's),
/// cracked first in its controller's precombat main: by the later windows the
/// casts have tapped it for {C} (census seed 29109: never activated in 15
/// groups).
pub(super) fn pick_land_ramp_early(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players.len() <= 2
        || !state.stack.is_empty()
        || state.step != TurnStep::PreCombatMain
        || !state.on_active_team(seat)
    {
        return None;
    }
    fetch_lands(state, seat, false, |card, ab| card.definition.is_land() && ab.mana_cost.cmc() > 0)
}

fn fetch_lands(
    state: &GameState,
    seat: usize,
    from_hand: bool,
    source_ok: impl Fn(&CardInstance, &ActivatedAbility) -> bool,
) -> Option<GameAction> {
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    let enough = lands >= ENOUGH_LANDS;
    let library = &state.players[seat].library;
    let holds_land = state.players[seat].hand.iter().any(|c| c.definition.is_land());
    for card in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            let mut fetches = land_fetches(&ab.effect);
            // Into hand: every turn from a permanent that stays, once from one that doesn't and only for want of a land.
            if fetches.is_empty() && (!(ab.sac_cost || ab.exile_self_cost) || !holds_land) {
                fetches = fetches_to(&ab.effect, true);
            }
            // A fetch land is a land for a land (Evolving Wilds), however many there are.
            let even = card.definition.is_land() && ab.sac_cost && ab.mana_cost.cmc() == 0;
            if fetches.is_empty()
                || enough && !even
                || !source_ok(card, ab)
                || ab.from_hand
                || ab.from_graveyard
                || (ab.tap_cost && card.tapped)
                || costs_a_threat(state, card, ab)
                || !fetches.iter().any(|f| library.iter().any(|c| state.evaluate_requirement_on_card(f, c, seat)))
            {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.accept(action.clone()).is_some() {
                return Some(action);
            }
        }
    }
    // "{cost}, discard this: search for a basic land" from hand (Greater
    // Tanuki's channel — never activated in a 183-deck census): taken while
    // the seat has fewer lands than the card costs, so it can't cast it yet.
    if !from_hand || enough {
        return None;
    }
    for card in state.players[seat].hand.iter().filter(|c| !c.definition.is_land()) {
        if lands as u32 >= card.definition.cost.cmc() {
            continue;
        }
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            let fetches = land_fetches(&ab.effect);
            if fetches.is_empty()
                || !ab.from_hand
                || !ab.discard_self_cost
                || !fetches.iter().any(|f| library.iter().any(|c| state.evaluate_requirement_on_card(f, c, seat)))
            {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.accept(action.clone()).is_some() {
                return Some(action);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end_step_before_seat_0(g: &mut GameState) {
        g.active_player_idx = 2;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
    }

    /// Greater Tanuki is channelled for a basic while its controller has fewer
    /// lands than it costs, and kept once it can be cast.
    #[test]
    fn greater_tanuki_channels_while_short_of_lands() {
        for (lands, want) in [(4, true), (6, false)] {
            let mut g = crate::game::multi_player_game(3);
            end_step_before_seat_0(&mut g);
            let tanuki = g.add_card_to_hand(0, crate::catalog::greater_tanuki());
            for _ in 0..lands {
                g.add_card_to_battlefield(0, crate::catalog::forest());
            }
            g.add_card_to_library(0, crate::catalog::forest());
            g.players[0].mana_pool.add(crate::mana::Color::Green, 3);
            let got = pick_land_ramp(&g, 0);
            assert_eq!(
                matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == tanuki),
                want,
                "{lands} lands"
            );
        }
    }

    /// Sakura-Tribe Elder is sacrificed for a basic in the end step before its
    /// controller's turn; a 2-player game never asks.
    #[test]
    fn sakura_tribe_elder_fetches_before_our_turn() {
        let mut g = crate::game::multi_player_game(3);
        let ste = g.add_card_to_battlefield(0, crate::catalog::sakura_tribe_elder());
        g.add_card_to_library(0, crate::catalog::forest());
        end_step_before_seat_0(&mut g);
        let got = pick_land_ramp(&g, 0);
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == ste), "got {got:?}");
        g.step = TurnStep::PreCombatMain;
        assert!(pick_land_ramp(&g, 0).is_none(), "not a window");
        let mut duel = crate::game::two_player_game();
        duel.add_card_to_battlefield(0, crate::catalog::sakura_tribe_elder());
        duel.add_card_to_library(0, crate::catalog::forest());
        duel.active_player_idx = 1;
        duel.step = TurnStep::End;
        assert!(pick_land_ramp(&duel, 0).is_none(), "two seats: untouched");
    }

    /// No land left to find, or a body worth keeping: no activation.
    #[test]
    fn no_fetch_without_a_land_or_at_the_cost_of_a_threat() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, crate::catalog::sakura_tribe_elder());
        g.add_card_to_library(0, crate::catalog::grizzly_bears());
        end_step_before_seat_0(&mut g);
        assert!(pick_land_ramp(&g, 0).is_none(), "the library has no basic");
        g.add_card_to_library(0, crate::catalog::forest());
        let mut g2 = crate::game::multi_player_game(3);
        let big = crate::card::CardDefinition { power: 4, toughness: 4, ..crate::catalog::sakura_tribe_elder() };
        g2.add_card_to_battlefield(0, big);
        g2.add_card_to_library(0, crate::catalog::forest());
        end_step_before_seat_0(&mut g2);
        assert!(pick_land_ramp(&g2, 0).is_none(), "a printed 4/4 isn't fodder");
        assert!(pick_land_ramp(&g, 0).is_some(), "the 1/1 is");
    }
    /// Fabled Passage's "then untap it" rides along; a land into hand counts from a source that stays, and from a map
    /// only for want of one.
    #[test]
    fn fetches_with_a_rider_or_into_hand() {
        let crack = |def: crate::card::CardDefinition, theirs: usize, held: bool| {
            let mut g = crate::game::multi_player_game(3);
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            if let Some(c) = g.battlefield_find_mut(id) {
                c.tapped = false;
            }
            for _ in 0..theirs {
                g.add_card_to_battlefield(1, crate::catalog::island());
            }
            if held {
                g.add_card_to_hand(0, crate::catalog::plains());
            }
            g.add_card_to_library(0, crate::catalog::plains());
            g.players[0].mana_pool.add(crate::mana::Color::White, 2);
            end_step_before_seat_0(&mut g);
            matches!(pick_land_ramp(&g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == id)
        };
        assert!(crack(crate::catalog::fabled_passage(), 0, true));
        assert!(!crack(crate::catalog::weathered_wayfarer(), 0, false));
        assert!(crack(crate::catalog::weathered_wayfarer(), 1, true));
        assert!(crack(crate::catalog::travelers_amulet(), 0, false));
        assert!(!crack(crate::catalog::travelers_amulet(), 0, true));
    }

    /// Burnished Hart pays {3} from untapped lands for two basics.
    #[test]
    fn burnished_hart_pays_and_fetches() {
        let mut g = crate::game::multi_player_game(3);
        let hart = g.add_card_to_battlefield(0, crate::catalog::burnished_hart());
        for _ in 0..3 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        g.add_card_to_library(0, crate::catalog::forest());
        g.add_card_to_library(0, crate::catalog::forest());
        end_step_before_seat_0(&mut g);
        let got = pick_land_ramp(&g, 0);
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == hart), "got {got:?}");
    }

    /// Myriad Landscape pays its {2} from other lands, never by tapping
    /// itself for {C} (census seed 29109: never activated in 15 groups).
    #[test]
    fn myriad_landscape_pays_from_other_lands() {
        let mut g = crate::game::multi_player_game(3);
        let land = g.add_card_to_battlefield(0, crate::catalog::myriad_landscape());
        g.battlefield_find_mut(land).unwrap().tapped = false;
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        g.add_card_to_library(0, crate::catalog::forest());
        g.add_card_to_library(0, crate::catalog::forest());
        end_step_before_seat_0(&mut g);
        let got = pick_land_ramp(&g, 0);
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == land), "got {got:?}");
        g.perform_action(got.unwrap()).expect("activate");
        crate::game::drain_stack(&mut g);
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Forest").count(), 4);
    }

    /// In its controller's precombat main the costed fetch land goes first;
    /// Sakura-Tribe Elder (a body, a free fetch) waits for the later windows.
    #[test]
    fn a_costed_fetch_land_is_cracked_before_the_casts() {
        let mut g = crate::game::multi_player_game(3);
        let land = g.add_card_to_battlefield(0, crate::catalog::myriad_landscape());
        let elder = g.add_card_to_battlefield(0, crate::catalog::sakura_tribe_elder());
        g.clear_sickness(elder);
        g.battlefield_find_mut(land).unwrap().tapped = false;
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
            g.add_card_to_library(0, crate::catalog::forest());
        }
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let got = pick_land_ramp_early(&g, 0);
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == land), "got {got:?}");
        g.battlefield_find_mut(land).unwrap().tapped = true;
        assert!(pick_land_ramp_early(&g, 0).is_none(), "the Elder waits");
    }
}
