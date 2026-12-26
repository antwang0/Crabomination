//! Statics behind "as long as …" (`StaticEffect::ungated`), and keywords lent by an effect: every
//! place that reads one has to see it (`scripts/audit_gate_peel.py`).

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};

use super::judge_kit::*;

/// "Creatures can't attack you unless their controller pays {1}" once there is an enduring story.
#[test]
fn cr_508_1d_dain_taxes_with_an_enduring_story() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dain_lord_of_the_iron_hills());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    let swing = GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(0) }]);
    let broke = |g: &crabomination::game::GameState| {
        let mut g = g.clone();
        g.players[1].mana_pool = Default::default();
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.perform_action(swing.clone()).is_ok()
    };
    assert!(broke(&g), "no story yet");
    for _ in 0..3 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    settle(&mut g);
    assert!(!broke(&g), "the tax is owed");
    g.players[1].mana_pool.add_colorless(1);
    assert!(attack(&mut g, bear, 0));
    assert_eq!(g.players[1].mana_pool.floating(), 0);
}

#[test]
fn queen_mother_ramonda_bars_the_small_while_monarch() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::queen_mother_ramonda());
    let foes = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant())];
    g.active_player_idx = 1;
    assert_eq!(foes.map(|f| attack(&mut g.clone(), f, 0)), [false, true]);
    g.monarch = Some(1);
    assert_eq!(foes.map(|f| attack(&mut g.clone(), f, 0)), [true, true]);
}

/// At thirty life nothing hurts the bearer, in combat or out of it.
#[test]
fn caduceus_shields_its_bearer_at_thirty() {
    for (total, hurt) in [(30, 0), (20, 3)] {
        let mut g = pod(2);
        let (wurm, giant) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::hill_giant()));
        let staff = ready(&mut g, 0, catalog::caduceus_staff_of_hermes());
        assert!(equip(&mut g, staff, wurm));
        g.players[0].life = total;
        g.players[1].life = 40;
        let mut h = g.clone();
        cast_by(&mut h, 1, catalog::lightning_bolt(), &[perm(wurm)]);
        assert_eq!(h.battlefield_find(wurm).unwrap().damage, hurt, "a Bolt at {total}");
        assert!(attack(&mut g, wurm, 1) && block(&mut g, &[(giant, wurm)]));
        while g.step != TurnStep::EndCombat {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.battlefield_find(wurm).unwrap().damage, hurt, "combat at {total}");
    }
}

/// Prowess an effect gave a spell is prowess on the battlefield (CR 702.108a).
#[test]
fn prowess_lent_to_a_spell_triggers() {
    let mut g = pod(2);
    cast(&mut g, catalog::swiftspears_teachings(), &[]);
    script(&mut g, [DecisionAnswer::Amount(1)]);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(has(&g, bear, Keyword::Prowess), "{}", asked(&g));
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(pt(&g, bear), (3, 3));
}

/// The third level's grant is seen by a bot, which casts the creature out of the graveyard.
#[test]
fn a_bot_casts_from_the_graveyard_by_a_gated_permission() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = pod(2);
    ready(&mut g, 0, catalog::valgavoth_the_lifeline());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    g.players[0].hand.clear();
    gains(&mut g, 0, 1);
    for _ in 0..8 {
        ready(&mut g, 0, catalog::forest());
    }
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PostCombatMain;
    let act = HeuristicBot::new().next_action(&g, 0);
    assert!(matches!(act, Some(GameAction::CastSpell { card_id, .. }) if card_id == wurm), "{act:?}");
}

/// `name`'s cast off a board of lands, tapped by the engine.
fn off_lands(lands: &[fn() -> crabomination::card::CardDefinition], def: crabomination::card::CardDefinition, target: Option<crabomination::game::types::Target>) -> (crabomination::game::GameState, crabomination::card::CardId) {
    let mut g = pod(2);
    for land in lands {
        ready(&mut g, 0, land());
    }
    let card_id = hand(&mut g, 0, def);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    crabomination::game::drain_stack(&mut g);
    settle(&mut g);
    (g, card_id)
}

/// CR 702.44: what counts the colors spent is paid with as many as there are.
#[test]
fn cr_702_44_sunburst_is_paid_in_many_colors() {
    let w = catalog::wastes;
    let lands = [w, w, w, w, catalog::forest, catalog::island, catalog::swamp, catalog::mountain];
    let (g, id) = off_lands(&lands, catalog::etched_oracle(), None);
    assert_eq!(pt(&g, id), (4, 4));
    let mut g = pod(2);
    let id = cast(&mut g, catalog::suncrusher(), &[]);
    assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), 5, "off a full pool");
}

/// "If at least three red mana was spent", "unless {W} was spent": a payment that can meet it does.
#[test]
fn a_payment_meets_the_colors_a_card_asks_after() {
    let lands = [catalog::island, catalog::island, catalog::mountain, catalog::mountain, catalog::mountain];
    let (g, _) = off_lands(&lands, catalog::slaying_fire(), Some(crabomination::game::types::Target::Player(1)));
    assert_eq!(life(&g, 1), 16);
    let lands = [catalog::island, catalog::island, catalog::island, catalog::island, catalog::plains];
    let (g, id) = off_lands(&lands, catalog::court_hussar(), None);
    assert!(on_board(&g, id));
}

/// Sunburst another card gives as the spell is cast is paid for the same way.
#[test]
fn cr_702_44_lent_sunburst_is_paid_in_many_colors() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lux_artillery());
    let id = cast(&mut g, catalog::myr_battlesphere(), &[]);
    assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), 5);
}

/// Adamant with two red and no more is still cast.
#[test]
fn colors_out_of_reach_leave_the_cost_alone() {
    let lands = [catalog::island, catalog::island, catalog::mountain, catalog::mountain];
    let (g, _) = off_lands(&lands, catalog::slaying_fire(), Some(crabomination::game::types::Target::Player(1)));
    assert_eq!(life(&g, 1), 17);
}

/// CR 107.4h: "for each {S} spent to cast this spell" is paid with the snow there is.
#[test]
fn cr_107_4h_a_card_that_counts_snow_is_paid_with_it() {
    let lands = [catalog::plains, catalog::plains, catalog::plains, catalog::snow_covered_plains, catalog::snow_covered_plains];
    let (g, _) = off_lands(&lands, catalog::search_for_glory(), None);
    assert_eq!(life(&g, 0), 22);
}
