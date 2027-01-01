//! Comprehensive Rules subrules no test had named, continued: cards with two sets of characteristics, merged and melded
//! permanents, ending a turn, speaking for another player, games within games, and the table.

use super::judge_kit::*;
use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::format::Format;
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let r = g.perform_action(action);
    drain_stack(g);
    r.is_ok()
}

fn bounce(g: &mut GameState, id: CardId) {
    cast(g, catalog::unsummon(), &[perm(id)]);
    settle(g);
}

/// CR 716.2a — a creature spell "that has an Adventure" needn't have gone on it; the Adventure itself isn't one.
#[test]
fn cr_716_2a_an_innkeepers_ear() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::edgewall_innkeeper());
    let was = cards(&g, 0);
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    let stomp = GameAction::CastAdventure { card_id: giant, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, stomp) && cards(&g, 0) == was, "an instant");
    let out = GameAction::CastAdventureCreature { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, out) && cards(&g, 0) == was + 1);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(cards(&g, 0), was + 1);
}

/// CR 716.2b, 707.2 — a copy of the creature has the Adventure: what a Clone of it is bounced as isn't.
#[test]
fn cr_716_2b_what_a_copied_giant_has() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::bonecrusher_giant());
    let clone = cast_copy(&mut g, catalog::clone_card(), giant);
    assert!(g.battlefield_find(clone).unwrap().definition.adventure.is_some());
    bounce(&mut g, clone);
    let c = g.players[0].hand.iter().find(|c| c.id == clone).unwrap();
    assert!(c.definition.name == "Clone" && c.definition.adventure.is_none());
}

/// CR 721.3a, c — an Omen is cast by its own characteristics, and shuffled in as it resolves.
#[test]
fn cr_721_3a_an_omen_at_instant_speed() {
    let mut g = pod(2);
    let dragon = hand(&mut g, 0, catalog::dirgur_island_dragon());
    g.active_player_idx = 1;
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let (bear, was) = (ready(&mut g, 1, catalog::grizzly_bears()), cards(&g, 0));
    let whole = GameAction::CastSpell { card_id: dragon, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(whole).is_err());
    let omen = GameAction::CastOmen { card_id: dragon, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, omen));
    assert!(tapped(&g, bear) && cards(&g, 0) == was && g.players[0].library.iter().any(|c| c.id == dragon));
}

/// CR 713.5b, 713.8a — a melded permanent leaves as both cards, each its own front face.
#[test]
fn cr_713_8a_brisela_comes_apart() {
    let mut g = pod(2);
    let halves = [ready(&mut g, 0, catalog::bruna_the_fading_light()), ready(&mut g, 0, catalog::gisela_the_broken_blade())];
    end_step(&mut g, 0);
    settle(&mut g);
    let angel = of_name(&g, "Brisela, Voice of Nightmares")[0];
    assert_eq!(pt(&g, angel), (9, 10));
    let mut h = g.clone();
    destroy(&mut h, angel);
    for id in halves {
        assert!(in_graveyard(&h, 0, id));
        let c = h.players[0].graveyard.iter().find(|c| c.id == id).unwrap();
        assert!(c.definition.power < 9);
    }
    // CR 713.8c — flickered, it comes back as two.
    resolve(&mut g, &Effect::Exile { what: Selector::This }, angel, 0);
    assert!(halves.iter().all(|&id| exiled(&g, id)));
}

/// CR 712.6c, 202.3b — a transformed permanent has the other face's characteristics and the front's mana value.
#[test]
fn cr_712_6c_the_face_thats_up() {
    let mut g = pod(2);
    let wolf = ready(&mut g, 0, catalog::huntmaster_of_the_fells());
    resolve(&mut g, &Effect::Transform { what: Selector::This }, wolf, 0);
    let c = g.computed_permanent(wolf).unwrap();
    assert!(!c.subtypes().creature_types.contains(&crabomination::card::CreatureType::Human));
    assert_eq!(name(&g, wolf), "Ravager of the Fells");
    bounce(&mut g, wolf);
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == wolf).unwrap().definition.name, "Huntmaster of the Fells");
}

/// CR 701.27h — "transformed permanent" is one with its back face up, not one that turned twice.
#[test]
fn cr_701_27h_transformed_and_back() {
    let mut g = pod(2);
    let fan = ready(&mut g, 0, catalog::mutagen_connoisseur());
    let wolf = ready(&mut g, 0, catalog::huntmaster_of_the_fells());
    let base = pt(&g, fan).0;
    for now in [base + 1, base] {
        g.turn_number += 1;
        resolve(&mut g, &Effect::Transform { what: Selector::This }, wolf, 0);
        assert_eq!(pt(&g, fan).0, now);
    }
}

/// CR 710.1a-b, 710.2 — a flipped card is its other half while it is on the battlefield, for the same mana value.
#[test]
fn cr_710_1b_a_gardener_flips() {
    let mut g = pod(2);
    for _ in 0..9 {
        ready(&mut g, 0, catalog::forest());
    }
    let monk = ready(&mut g, 0, catalog::budoka_gardener());
    let land = hand(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![land])]);
    assert!(activate(&mut g, monk, 0, &[]));
    settle(&mut g);
    assert_eq!(name(&g, monk), "Dokai, Weaver of Life", "{}", asked(&g));
    assert_eq!(pt(&g, monk), (3, 3));
    let clone = cast_copy(&mut g, catalog::clone_card(), monk);
    assert_eq!(name(&g, clone), "Budoka Gardener", "flipped is a status (CR 110.5a)");
    bounce(&mut g, monk);
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == monk).unwrap().definition.name, "Budoka Gardener");
}

/// CR 731.2c — a creature something mutated onto hasn't just arrived, and what affected it still does.
#[test]
fn cr_731_2c_a_host_keeps_its_place() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::giant_growth(), &[perm(host)]);
    plus(&mut g, host, 1);
    let beast = hand(&mut g, 0, catalog::gemrazer());
    assert!(act(&mut g, GameAction::CastMutate { card_id: beast, target: host, on_top: true, x_value: None }));
    settle(&mut g);
    let pile = of_name(&g, "Gemrazer")[0];
    assert_eq!(pt(&g, pile), (8, 8));
    assert!(attack(&mut g, pile, 1), "not summoning sick");
}

/// CR 731.3a, d — a merged permanent dies as all its cards, and a Rest in Peace exiles each.
#[test]
fn cr_731_3d_a_pile_at_rest() {
    for peace in [false, true] {
        let mut g = pod(2);
        let host = ready(&mut g, 0, catalog::craw_wurm());
        let beast = hand(&mut g, 0, catalog::gemrazer());
        assert!(act(&mut g, GameAction::CastMutate { card_id: beast, target: host, on_top: false, x_value: None }));
        settle(&mut g);
        if peace {
            ready(&mut g, 1, catalog::rest_in_peace());
        }
        let pile = of_name(&g, "Craw Wurm")[0];
        destroy(&mut g, pile);
        let buried = g.players[0].graveyard.iter().filter(|c| ["Craw Wurm", "Gemrazer"].contains(&c.definition.name)).count();
        let away = g.exile.iter().filter(|c| ["Craw Wurm", "Gemrazer"].contains(&c.definition.name)).count();
        assert_eq!((buried, away), if peace { (0, 2) } else { (2, 0) });
    }
}

/// CR 731.3e — a token under a card: the card goes, the token ceases.
#[test]
fn cr_731_3e_a_token_in_the_pile() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    resolve(&mut g, &crabomination::effect::shortcut::token_copy_of(crabomination::effect::PlayerRef::You, Value::ONE, Selector::This), wurm, 0);
    let token = tokens(&g, 0)[0];
    let beast = hand(&mut g, 0, catalog::gemrazer());
    assert!(act(&mut g, GameAction::CastMutate { card_id: beast, target: token, on_top: true, x_value: None }));
    settle(&mut g);
    let pile = of_name(&g, "Gemrazer")[0];
    destroy(&mut g, pile);
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Gemrazer"));
    assert!(!g.players[0].graveyard.iter().any(|c| c.definition.name == "Craw Wurm"));
}

/// CR 725.1c, f — ending the turn checks state-based actions with nobody getting priority, and what triggered waits for cleanup.
#[test]
fn cr_725_1f_a_turn_ends_over_a_death() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let was = life(&g, 1);
    g.battlefield_find_mut(bear).unwrap().damage = 2;
    flood(&mut g, 0);
    let card_id = hand(&mut g, 0, catalog::time_stop());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).ok();
    drain_stack(&mut g);
    assert!(exiled(&g, card_id), "exiled with the stack");
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(was - life(&g, 1), 1);
}

/// CR 725.1, 614.10 — a turn ended in its first main phase has no combat and no end step.
#[test]
fn cr_725_1_no_end_step_to_hear() {
    let mut g = pod(2);
    let lure = ready(&mut g, 0, catalog::ball_lightning());
    let clock = ready(&mut g, 0, catalog::sundial_of_the_infinite());
    assert!(activate(&mut g, clock, 0, &[]));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, lure), "its end step never came");
}

/// CR 724.5a — what the controlled player pays with is theirs.
#[test]
fn cr_724_5a_a_slaves_mana() {
    let mut g = pod(2);
    let slaver = ready(&mut g, 0, catalog::mindslaver());
    assert!(activate(&mut g, slaver, 0, &[face(1)]));
    let land = ready(&mut g, 1, catalog::mountain());
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    until(&mut g, 1, TurnStep::PreCombatMain);
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 1;
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: None };
    let was = life(&g, 1);
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(tapped(&g, land) && was - life(&g, 1) == 3);
}

/// CR 729.1a — life lost "from radiation" is the rad trigger's.
#[test]
fn cr_729_1a_strong_likes_it() {
    for strong in [false, true] {
        let mut g = pod(2);
        if strong {
            ready(&mut g, 0, catalog::strong_the_brutish_thespian());
        }
        g.players[0].rad_counters = 3;
        for _ in 0..4 {
            on_top(&mut g, 0, catalog::grizzly_bears());
        }
        let was = life(&g, 0);
        g.active_player_idx = 1;
        until(&mut g, 0, TurnStep::PreCombatMain);
        settle(&mut g);
        assert_eq!(life(&g, 0) - was, if strong { 3 } else { -3 });
        assert_eq!(g.players[0].rad_counters, 0);
    }
}

/// CR 732.2b — night turns to day when the last turn's player cast two spells.
#[test]
fn cr_732_2b_two_spells_bring_the_day() {
    for (n, day) in [(1, false), (2, true)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::gavony_dawnguard());
        enters(&mut g, 0, catalog::gavony_dawnguard());
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert_eq!(g.day_night, Some(crabomination::game::types::DayNight::Night));
        for _ in 0..n {
            cast(&mut g, catalog::sol_ring(), &[]);
        }
        until(&mut g, 1, TurnStep::Draw);
        assert_eq!(g.day_night == Some(crabomination::game::types::DayNight::Day), day);
    }
}

/// CR 732.2c — no card has said so: it's neither.
#[test]
fn cr_732_2c_neither_day_nor_night() {
    let mut g = pod(2);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(g.day_night, None);
}

/// CR 802.4b — each defender's blocks are judged alone: menace asks for two from the same player.
#[test]
fn cr_802_4b_one_from_each_is_not_two() {
    let mut g = pod(3);
    let ogre = ready(&mut g, 0, catalog::boggart_brute());
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears()));
    assert!(attack(&mut g, ogre, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(a, ogre), (b, ogre)])).is_err());
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(a, ogre)])).is_err());
}

/// CR 802.3a — "can't attack alone" counts the whole attack, whomever the others go for.
#[test]
fn cr_802_3a_company_in_another_direction() {
    for friend in [false, true] {
        let mut g = pod(3);
        let (mog, bear) = (ready(&mut g, 0, catalog::mogg_flunkies()), ready(&mut g, 0, catalog::grizzly_bears()));
        let plan: Vec<_> = if friend { vec![(mog, 1), (bear, 2)] } else { vec![(mog, 1)] };
        assert_eq!(attack_all(&mut g, &plan), friend);
    }
}

/// CR 104.3h, 810 — a team whose players have all lost has lost; its last opponents win together.
#[test]
fn cr_104_3g_a_team_loses_together() {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    for seat in [2, 3] {
        assert!(!g.game_over.is_some());
        g.players[seat].life = 0;
        settle(&mut g);
    }
    assert!(g.game_over.is_some());
}

/// CR 103.4a-d — what each game starts at.
#[test]
fn cr_103_4_starting_life() {
    for (format, n, life) in [(Format::TwoHeadedGiant, 4, 30), (Format::Commander, 4, 40), (Format::Commander, 2, 40)] {
        let mut g = pod(n);
        g.apply_format(format);
        assert!((0..n).all(|s| g.effective_life(s) == life), "{format:?}");
    }
}

/// CR 119.4a — a team pays life out of one total.
#[test]
fn cr_119_4a_a_teams_life_to_pay() {
    let mut g = pod(4);
    g.apply_format(Format::TwoHeadedGiant);
    let bank = ready(&mut g, 0, catalog::yawgmoths_bargain());
    let was = g.effective_life(1);
    assert!(activate(&mut g, bank, 0, &[]));
    assert_eq!((was - g.effective_life(1), was - g.effective_life(0)), (1, 1));
}

/// CR 805.10f, 810 — a team attacks as one and its damage is one step.
#[test]
fn cr_805_10f_both_heads_swing() {
    let mut g = pod(4);
    g.apply_format(Format::TwoHeadedGiant);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    let was = g.effective_life(2);
    assert!(attack_all(&mut g, &[(a, 2), (b, 3)]));
    combat(&mut g);
    assert_eq!(was - g.effective_life(2), 8);
}

/// CR 310.9d, 508.5 — the "defending player" of an attack on a battle is its protector.
#[test]
fn cr_310_9d_a_protector_is_the_defender() {
    let mut g = pod(3);
    let siege = enters(&mut g, 0, catalog::invasion_of_zendikar());
    let keeper = g.battlefield_find(siege).unwrap().protected_by.unwrap();
    let crusher = ready(&mut g, 0, catalog::ulamogs_crusher());
    for seat in [1, 2] {
        for _ in 0..3 {
            ready(&mut g, seat, catalog::mind_stone());
        }
    }
    assert!(swing_at(&mut g, crusher, AttackTarget::Battle(siege)));
    settle(&mut g);
    for seat in [1, 2] {
        let left = g.battlefield.iter().filter(|c| c.controller == seat).count();
        assert_eq!(left, if seat == keeper { 1 } else { 3 });
    }
}

/// CR 120.3h — damage to a battle takes that many defense counters.
#[test]
fn cr_120_3h_a_battle_worn_down() {
    let mut g = pod(2);
    let siege = enters(&mut g, 0, catalog::invasion_of_zendikar());
    let had = count(&g, siege, CounterType::Defense);
    cast(&mut g, catalog::lightning_bolt(), &[perm(siege)]);
    assert!(!on_board(&g, siege) || had - count(&g, siege, CounterType::Defense) == 3);
}

/// CR 306.5a, 614.1c — a planeswalker's loyalty is printed until it enters; doubled, it enters with twice that.
#[test]
fn cr_306_5a_loyalty_as_it_enters() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let jace = cast(&mut g, catalog::jace_beleren(), &[]);
    assert_eq!(count(&g, jace, CounterType::Loyalty), 6);
}

/// CR 301.7a-b — a Vehicle has its printed power as soon as it is a creature, and a set one over that.
#[test]
fn cr_301_7b_a_copter_crewed() {
    let mut g = pod(2);
    let (ship, pilot) = (ready(&mut g, 0, catalog::smugglers_copter()), ready(&mut g, 0, catalog::grizzly_bears()));
    plus(&mut g, ship, 1);
    assert!(act(&mut g, GameAction::Crew { vehicle: ship, crew_creatures: vec![pilot] }));
    assert_eq!(pt(&g, ship), (4, 4));
}

/// CR 303.4m — "enchanted creature" of something that isn't an Aura is whatever it's attached to.
#[test]
fn cr_303_4m_an_aura_no_more() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let licid = ready(&mut g, 0, catalog::quickening_licid());
    assert!(activate(&mut g, licid, 0, &[perm(bear)]));
    assert!(has(&g, bear, Keyword::FirstStrike) && g.battlefield_find(licid).unwrap().attached_to == Some(bear));
}

/// CR 303.4k — an Aura turned face up goes onto something it can enchant.
#[test]
fn cr_303_4k_an_aura_unmasked() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = hand(&mut g, 0, catalog::gift_of_doom());
    assert!(act(&mut g, GameAction::CastFaceDown { card_id: aura }));
    let food = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![food]), DecisionAnswer::Target(perm(bear)), DecisionAnswer::Cards(vec![bear])]);
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: aura }));
    settle(&mut g);
    let host = g.battlefield_find(aura).and_then(|c| c.attached_to);
    assert!(host.is_some_and(|h| has(&g, h, Keyword::Deathtouch) && has(&g, h, Keyword::Indestructible)), "{}", asked(&g));
}

/// CR 400.7e — "when this Aura is put into a graveyard" finds the card there.
#[test]
fn cr_400_7e_rancor_comes_home() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::rancor(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert!(in_hand(&g, 0, aura));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::rest_in_peace());
    let aura = cast(&mut g, catalog::rancor(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert!(exiled(&g, aura));
}

/// CR 400.11c — what is outside the game isn't there to be found by what looks at a graveyard or an exile.
#[test]
fn cr_400_11b_a_wish_stays_in_the_game() {
    let mut g = pod(2);
    let bolt = g.add_card_to_sideboard(0, catalog::volcanic_fallout());
    let day = g.add_card_to_sideboard(0, catalog::day_of_judgment());
    script(&mut g, [DecisionAnswer::Search(Some(day)), DecisionAnswer::Cards(vec![day])]);
    let wish = cast(&mut g, catalog::burning_wish(), &[]);
    assert!(exiled(&g, wish) && in_hand(&g, 0, day) && !in_hand(&g, 0, bolt), "{}", asked(&g));
}

/// CR 205.4f — two worlds: the older one goes.
#[test]
fn cr_205_4f_one_world() {
    let mut g = pod(2);
    let old = cast(&mut g, catalog::the_abyss(), &[]);
    settle(&mut g);
    g.active_player_idx = 1;
    let new = cast_by(&mut g, 1, catalog::concordant_crossroads(), &[]);
    settle(&mut g);
    assert!(!on_board(&g, old) && on_board(&g, new));
}

/// CR 205.4c — a dual land isn't basic for all its basic types.
#[test]
fn cr_205_4c_a_dual_is_nonbasic() {
    let mut g = pod(2);
    let (dual, plain) = (ready(&mut g, 1, catalog::bayou()), ready(&mut g, 1, catalog::forest()));
    let waste = ready(&mut g, 0, catalog::wasteland());
    assert!(!activate(&mut g.clone(), waste, 1, &[perm(plain)]));
    assert!(activate(&mut g, waste, 1, &[perm(dual)]) && !on_board(&g, dual));
}

/// CR 202.3g, 202.2d — a Phyrexian symbol is one mana and its color, a hybrid both of its colors.
#[test]
fn cr_202_3g_what_a_symbol_counts() {
    for (def, mv, colors) in [
        (catalog::gitaxian_probe(), 1, vec![Color::Blue]),
        (catalog::kitchen_finks(), 3, vec![Color::White, Color::Green]),
        (catalog::spectral_procession(), 6, vec![Color::White]),
    ] {
        assert_eq!(def.cost.cmc(), mv, "{}", def.name);
        assert!(colors.iter().all(|c| def.printed_color_set().contains(*c)) && def.printed_color_set().iter().count() == colors.len());
    }
}

/// CR 122.1e — a planeswalker with no loyalty goes at the next check.
#[test]
fn cr_122_1e_out_of_loyalty() {
    let mut g = pod(2);
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    cast(&mut g, catalog::lightning_bolt(), &[perm(jace)]);
    settle(&mut g);
    assert!(in_graveyard(&g, 1, jace));
}

/// CR 208.2b — a size chosen as it enters is a base one: counters go on top.
#[test]
fn cr_208_2b_primal_clays_size() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    let clay = cast(&mut g, catalog::primal_clay(), &[]);
    assert!(pt(&g, clay) == (2, 2) && has(&g, clay, Keyword::Flying));
    plus(&mut g, clay, 1);
    assert_eq!(pt(&g, clay), (3, 3));
    assert_eq!(count(&g, clay, PLUS), 1);
}
