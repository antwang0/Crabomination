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

/// CR 510.2: all of a combat's damage is dealt at once, so lifelink out of it doesn't raise the shield in time.
#[test]
fn cr_510_2_a_shield_is_judged_before_the_lifelink() {
    let mut g = pod(2);
    let (wurm, giant) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::hill_giant()));
    let staff = ready(&mut g, 0, catalog::caduceus_staff_of_hermes());
    assert!(equip(&mut g, staff, wurm));
    g.players[0].life = 29;
    g.players[1].life = 40;
    assert!(attack(&mut g, wurm, 1) && block(&mut g, &[(giant, wurm)]));
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.players[0].life > 30, "the lifelink came");
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 3, "at 29 as the damage was dealt");
}

/// CR 608.2h: Breath of Fury destroyed in response still has its creature sacrificed; nothing is attached, so no more.
#[test]
fn a_breath_of_fury_that_is_gone_still_costs_its_creature() {
    let mut g = pod(2);
    let (host, spare) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    let aura = ready(&mut g, 0, catalog::breath_of_fury());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    assert!(attack(&mut g, host, 1));
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    destroy(&mut g, aura);
    settle(&mut g);
    assert!(!on_board(&g, host) && on_board(&g, spare));
    assert_eq!(g.additional_combat_phases, 0);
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

/// CR 702.6e: "sacrifice this Equipment", "return it to its owner's hand" and "put a counter on it" name the one
/// that lent the ability, whatever else the creature carries.
#[test]
fn cr_702_6e_an_ability_names_the_equipment_that_lent_it() {
    let worn = |def: crabomination::card::CardDefinition| {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let quiver = ready(&mut g, 0, catalog::wolfhunters_quiver());
        let other = ready(&mut g, 0, def);
        assert!(equip(&mut g, quiver, bear) && equip(&mut g, other, bear));
        (g, bear, quiver, other)
    };
    let foe = crabomination::game::types::Target::Player(1);
    let (mut g, bear, quiver, torch) = worn(catalog::blazing_torch());
    assert!(activate(&mut g, bear, 2, &[foe.clone()]));
    assert_eq!((on_board(&g, quiver), on_board(&g, torch), life(&g, 1)), (true, false, 18));
    let (mut g, bear, quiver, boomerang) = worn(catalog::trusty_boomerang());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(activate(&mut g, bear, 2, &[perm(elf)]));
    assert!(on_board(&g, quiver) && in_hand(&g, 0, boomerang) && tapped(&g, elf));
    let (mut g, bear, quiver, hankyu) = worn(catalog::hankyu());
    assert!(activate(&mut g, bear, 2, &[]));
    assert_eq!([quiver, hankyu].map(|e| count(&g, e, CounterType::Aim)), [0, 1]);
    let (mut g, bear, quiver, torch) = worn(catalog::sunfire_torch());
    script(&mut g, [yes(), DecisionAnswer::Target(foe.clone())]);
    assert!(attack(&mut g, bear, 1));
    assert_eq!((on_board(&g, quiver), on_board(&g, torch), life(&g, 1)), (true, false, 18), "{}", asked(&g));
}

/// Two alike: each trigger sacrifices its own.
#[test]
fn cr_702_6e_two_torches_are_two_sacrifices() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..2 {
        let torch = ready(&mut g, 0, catalog::sunfire_torch());
        assert!(equip(&mut g, torch, bear));
    }
    script(&mut g, [yes(), yes()]);
    assert!(attack(&mut g, bear, 1));
    settle(&mut g);
    assert_eq!(named(&g, "Sunfire Torch"), 0, "{}", asked(&g));
}

/// Any one color, colorless, or the colors spent on an ability.
#[test]
fn the_other_questions_about_the_mana_spent() {
    let w = catalog::wastes;
    let (g, id) = off_lands(&[w, w, catalog::forest, catalog::forest, catalog::forest], catalog::henge_walker(), None);
    assert_eq!(pt(&g, id), (3, 3));
    let mut lands: Vec<fn() -> crabomination::card::CardDefinition> = vec![catalog::forest; 7];
    lands.push(w);
    let (g, _) = off_lands(&lands, catalog::drowner_of_truth(), None);
    assert_eq!(tokens(&g, 0).len(), 2);
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::paragon_of_modernity());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), 1);
}

/// CR 616.1: of two umbra armors, the cheaper goes.
#[test]
fn cr_616_1_the_lesser_umbra_is_given_up() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let dear = cast(&mut g, catalog::mammoth_umbra(), &[perm(bear)]);
    let cheap = cast(&mut g, catalog::hyena_umbra(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert_eq!([bear, dear, cheap].map(|i| on_board(&g, i)), [true, true, false]);
}

/// ... and by a Spacecraft's lit band, which it knows only then.
#[test]
fn a_bot_casts_by_a_station_bands_permission() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::exploration_broodship());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    g.players[0].hand.clear();
    for _ in 0..8 {
        ready(&mut g, 0, catalog::forest());
    }
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    let casts = |g: &crabomination::game::GameState| {
        let act = HeuristicBot::new().next_action(g, 0);
        matches!(act, Some(GameAction::CastSpell { card_id, .. }) if card_id == bear)
    };
    assert!(!casts(&g));
    put(&mut g, ship, CounterType::Charge, 8);
    g.battlefield_find_mut(ship).unwrap().tapped = true;
    assert!(casts(&g), "{:?}", HeuristicBot::new().next_action(&g, 0));
}

/// "Attacking that player or a planeswalker they control": the tokens' controller says which.
#[test]
fn adelines_soldiers_may_go_for_the_planeswalker() {
    use crabomination::game::types::AttackTarget::{Planeswalker, Player};
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::adeline_resplendent_cathar());
    walker(&mut g, 1, catalog::jace_beleren(), 3);
    assert!(attack(&mut g, id, 1));
    let kids = tokens(&g, 0);
    let mut at: Vec<_> = g.attacking().iter().filter(|a| kids.contains(&a.attacker)).map(|a| a.target).collect();
    at.sort_by_key(|t| matches!(t, Player(2)));
    assert!(matches!(at[..], [Player(1) | Planeswalker(_), Player(2)]), "{at:?}");
    assert!(kids.iter().all(|&k| tapped(&g, k)));
}

/// "Unless two or more colors of mana were spent": one color and colorless, if that will do.
#[test]
fn steel_exemplar_is_paid_in_one_color() {
    let w = catalog::wastes;
    let lands = [catalog::island, catalog::mountain, catalog::mountain, catalog::mountain, w, w, catalog::forest];
    let (g, id) = off_lands(&lands, catalog::steel_exemplar(), None);
    assert_eq!(pt(&g, id), (6, 6));
    let (g, id) = off_lands(&[catalog::island, catalog::mountain, w, w, w, w, w], catalog::steel_exemplar(), None);
    assert_eq!(pt(&g, id), (6, 6), "all of it colorless");
    let (g, id) = off_lands(&[catalog::island, catalog::mountain, catalog::forest, w, w], catalog::steel_exemplar(), None);
    assert_eq!(pt(&g, id), (4, 4));
}
/// An Aura that copies what it enchants goes on what it may enchant, not only on creatures.
#[test]
fn a_bot_enchants_an_artifact_with_mechanized_production() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = pod(4);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..5 {
        ready(&mut g, 0, catalog::island());
    }
    let aura = hand(&mut g, 0, catalog::mechanized_production());
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    let act = HeuristicBot::new().next_action(&g, 0);
    assert!(matches!(&act, Some(GameAction::CastSpell { card_id, target: Some(t), .. }) if *card_id == aura && *t == perm(ring)), "{act:?}");
}

/// Played through the bot's own step, not the picker's: with blocks in, idle mana goes into an attack that got
/// through, a land's pump too, and all of it when that is lethal.
#[test]
fn a_bot_pumps_what_got_through() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let dealt = |def: crabomination::card::CardDefinition, land: fn() -> crabomination::card::CardDefinition, held: bool, at: i32| {
        let mut g = pod(4);
        ready(&mut g, 0, def);
        ready(&mut g, 0, catalog::craw_wurm());
        for _ in 0..4 {
            ready(&mut g, 0, land());
            ready(&mut g, 0, catalog::mountain());
        }
        if held {
            // Held for a creature to aim at; it wants the mana.
            hand(&mut g, 0, catalog::fireball());
        }
        for s in 1..4 {
            g.players[s].life = at;
        }
        let mut bot = HeuristicBot::new();
        while g.step != TurnStep::PostCombatMain && g.active_player_idx == 0 {
            let seat = g.pending_decision.as_ref().map_or(g.priority.player_with_priority, |d| d.acting_player());
            let act = if seat == 0 { bot.next_action(&g, 0).unwrap_or(GameAction::PassPriority) } else { GameAction::PassPriority };
            g.perform_action(act).unwrap();
        }
        (1..4).map(|s| at - life(&g, s)).sum::<i32>()
    };
    assert_eq!(dealt(catalog::shivan_dragon(), catalog::mountain, false, 90), 5 + 6 + 8);
    assert!(dealt(catalog::kessig_wolf_run(), catalog::forest, false, 90) >= 6 + 6);
    assert!(dealt(catalog::shivan_dragon(), catalog::mountain, true, 90) <= 5 + 6);
}

/// A spell cast in the middle of a combat is answered like any other: by the attacker, once the attack is
/// declared, and by the defender, once the blocks are.
#[test]
fn a_bot_answers_a_spell_cast_in_combat() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let play = |g: &mut crabomination::game::GameState, bot: &mut HeuristicBot, me: usize, until: TurnStep| {
        while g.step != until || until == TurnStep::DeclareAttackers && g.attacking().is_empty() || until == TurnStep::DeclareBlockers && !g.blockers_declared() {
            let seat = g.pending_decision.as_ref().map_or(g.priority.player_with_priority, |d| d.acting_player());
            let act = if seat == me { bot.next_action(g, me).unwrap_or(GameAction::PassPriority) } else { GameAction::PassPriority };
            g.perform_action(act).unwrap();
        }
    };
    let answer = |g: &mut crabomination::game::GameState, bot: &mut HeuristicBot, me: usize, victim, counter| {
        let spell = announce(g, 1 - me, catalog::murder(), &[perm(victim)]);
        flood(g, me);
        g.priority.player_with_priority = me;
        let act = bot.next_action(g, me);
        assert!(
            matches!(&act, Some(GameAction::CastSpell { card_id, target: Some(t), .. }) if *card_id == counter && *t == perm(spell)),
            "seat {me} in {:?}: {act:?}",
            g.step
        );
    };
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::shivan_dragon());
    let counter = hand(&mut g, 0, catalog::counterspell());
    let mut bot = HeuristicBot::new();
    play(&mut g, &mut bot, 0, TurnStep::DeclareAttackers);
    answer(&mut g, &mut bot, 0, dragon, counter);

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let counter = hand(&mut g, 1, catalog::counterspell());
    assert!(attack(&mut g, bear, 1));
    let mut bot = HeuristicBot::new();
    play(&mut g, &mut bot, 1, TurnStep::DeclareBlockers);
    answer(&mut g, &mut bot, 1, wurm, counter);
}
