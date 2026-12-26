//! Cards no test had ever played, fifth part; those of one shape share a test.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// "Search your library and/or graveyard for a card named …": found in either.
#[test]
fn heralds_of_a_planeswalker() {
    type Row = (CardDefinition, CardDefinition, bool);
    let rows: Vec<Row> = vec![
        (catalog::chandras_flame_wave(), catalog::chandra_flames_fury(), true),
        (catalog::chandras_outburst(), catalog::chandra_bold_pyromancer(), true),
        (catalog::vraskas_stoneglare(), catalog::vraska_regal_gorgon(), false),
        (catalog::basris_aegis(), catalog::basri_devoted_paladin(), false),
        (catalog::lilianas_influence(), catalog::liliana_death_wielder(), false),
        (catalog::grasping_current(), catalog::jace_ingenious_mind_mage(), false),
    ];
    for (spell, walker, at_player) in rows {
        for buried in [false, true] {
            let mut g = pod(2);
            let name = spell.name;
            let bear = ready(&mut g, 1, catalog::grizzly_bears());
            let id = if buried { bury(&mut g, 0, walker.clone()) } else { g.add_card_to_library(0, walker.clone()) };
            let found = DecisionAnswer::Search(Some(id));
            if matches!(name, "Vraska's Stoneglare" | "Basri's Aegis") { script(&mut g, [yes(), found]) } else { script(&mut g, [found]) }
            let target = match name {
                "Liliana's Influence" => vec![],
                _ if at_player => vec![Target::Player(1)],
                _ => vec![perm(bear)],
            };
            let card = hand(&mut g, 0, spell.clone());
            assert!(cast_x(&mut g, card, &target, None, None));
            assert!(in_hand(&g, 0, id), "{name}, buried: {buried}: {}", asked(&g).chars().take(600).collect::<String>());
        }
    }
}

/// "Look at the top four. You may reveal a … card": the right one, and the rest to the bottom.
#[test]
fn scouts_that_look_at_four() {
    for (scout, wanted) in [
        (catalog::eclipsed_flamekin(), catalog::island()),
        (catalog::eclipsed_kithkin(), catalog::plains()),
        (catalog::eclipsed_boggart(), catalog::raging_goblin()),
        (catalog::arcanists_owl(), catalog::sol_ring()),
        (catalog::sumala_woodshaper(), catalog::grizzly_bears()),
    ] {
        let mut g = pod(2);
        let name = scout.name;
        g.players[0].library.clear();
        for _ in 0..6 {
            g.add_card_to_library(0, catalog::opt());
        }
        let id = on_top(&mut g, 0, wanted);
        let decoy = on_top(&mut g, 0, catalog::opt());
        script(&mut g, [DecisionAnswer::Cards(vec![id])]);
        enters(&mut g, 0, scout);
        assert!(in_hand(&g, 0, id) && !in_hand(&g, 0, decoy), "{name}: {}", asked(&g));
        assert_eq!(g.players[0].library.len(), 7, "{name}");
    }
}

/// The Ice Age depletion lands: tapped for mana they gain a counter, stay tapped a turn, and lose it in the upkeep.
#[test]
fn depletion_lands() {
    for (def, colors) in [
        (catalog::veldt(), [Color::Green, Color::White]),
        (catalog::timberline_ridge(), [Color::Red, Color::Green]),
        (catalog::river_delta(), [Color::Blue, Color::Black]),
        (catalog::lava_tubes(), [Color::Black, Color::Red]),
        (catalog::land_cap(), [Color::White, Color::Blue]),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let land = ready(&mut g, 0, def);
        g.priority.player_with_priority = 0;
        let tap = GameAction::ActivateAbility { card_id: land, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
        script(&mut g, [DecisionAnswer::Color(colors[1])]);
        g.perform_action(tap).unwrap();
        drain_stack(&mut g);
        assert_eq!(colors.iter().map(|&c| g.players[0].mana_pool.amount(c)).sum::<u32>(), 1, "{name}");
        assert_eq!(count(&g, land, CounterType::Depletion), 1, "{name}");
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert_eq!((tapped(&g, land), count(&g, land, CounterType::Depletion)), (true, 0), "{name}");
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert!(!tapped(&g, land), "{name}");
    }
}

/// The Theros Ordeals: the third counter sacrifices the Aura for its reward.
#[test]
fn ordeals() {
    let run = |def: CardDefinition| {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        plus(&mut g, bear, 2);
        for _ in 0..3 {
            hand(&mut g, 1, catalog::forest());
        }
        let aura = cast(&mut g, def, &[perm(bear)]);
        assert!(attack(&mut g, bear, 1));
        assert!(!on_board(&g, aura) && pt(&g, bear) == (5, 5));
        (cards(&g, 1), life(&g, 1))
    };
    assert_eq!(run(catalog::ordeal_of_erebos()), (1, 20));
    assert_eq!(run(catalog::ordeal_of_purphoros()), (3, 17));
}

/// The Urza's Saga verse enchantments: a counter an upkeep, and X of them for the finish.
#[test]
fn verses_sung_to_the_end() {
    let sung = |def: CardDefinition| {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        for _ in 0..2 {
            script(&mut g, [yes()]);
            upkeep(&mut g, 0);
        }
        assert_eq!(count(&g, id, CounterType::Verse), 2);
        (g, id)
    };
    let (mut g, revel) = sung(catalog::midsummer_revel());
    assert!(activate(&mut g, revel, 0, &[]));
    assert_eq!(tokens(&g, 0).iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(3, 3), (3, 3)]);
    let (mut g, dance) = sung(catalog::war_dance());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, dance, 0, &[perm(bear)]));
    assert_eq!(pt(&g, bear), (4, 4));
    let (mut g, liturgy) = sung(catalog::serras_liturgy());
    let rings = [ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 1, catalog::memnite())];
    assert!(activate(&mut g, liturgy, 0, &rings.map(perm)));
    assert!(rings.iter().all(|&r| !on_board(&g, r)));
    let (mut g, refrain) = sung(catalog::lilting_refrain());
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let bear = announce(&mut g, 1, catalog::grizzly_bears(), &[]);
    g.players[1].mana_pool.empty();
    assert!(activate(&mut g, refrain, 0, &[perm(bear)]));
    assert!(in_graveyard(&g, 1, bear));
}

#[test]
fn level_up() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::level_up(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (3, 3));
    plus(&mut g, bear, 3);
    let held = cards(&g, 0);
    assert!(attack(&mut g, bear, 1));
    assert_eq!((pt(&g, bear), cards(&g, 0) - held), ((10, 10), 1));
}

#[test]
fn bloodcurdler() {
    let mut g = pod(2);
    let horror = ready(&mut g, 0, catalog::bloodcurdler());
    for _ in 0..6 {
        bury(&mut g, 0, catalog::forest());
    }
    assert_eq!(pt(&g, horror), (1, 1));
    upkeep(&mut g, 0);
    assert_eq!((pt(&g, horror), g.players[0].graveyard.len()), ((2, 2), 7));
    end_step(&mut g, 0);
    assert_eq!(g.players[0].graveyard.len(), 5);
}

#[test]
fn stolen_strategy() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::stolen_strategy());
    let a = on_top(&mut g, 1, catalog::grizzly_bears());
    let b = on_top(&mut g, 2, catalog::forest());
    upkeep(&mut g, 0);
    assert!(exiled(&g, a) && exiled(&g, b));
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: a, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.battlefield_find(a).map(|c| c.controller), g.players[0].mana_pool.total()), (Some(0), 0));
    assert!(g.perform_action(GameAction::PlayLand(b)).is_err());
}

#[test]
fn spike_breeder_and_phantom_nishoba() {
    let mut g = pod(2);
    let spike = enters(&mut g, 0, catalog::spike_breeder());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, spike, 0, &[perm(bear)]) && activate(&mut g, spike, 1, &[]));
    assert_eq!((pt(&g, spike), pt(&g, bear), tokens(&g, 0).len()), ((1, 1), (3, 3), 1));
    let nishoba = enters(&mut g, 0, catalog::phantom_nishoba());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(nishoba)]);
    assert_eq!((pt(&g, nishoba), g.battlefield_find(nishoba).unwrap().damage), ((6, 6), 0));
    g.clear_sickness(nishoba);
    fight_out(&mut g, &[(nishoba, 1)], &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (26, 14));
}

#[test]
fn ashlings_command() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::ashlings_command());
    flood(&mut g, 0);
    let held = cards(&g, 0) - 1;
    let cast = GameAction::CastSpellSpree { card_id, spree_modes: vec![1, 2], target: Some(Target::Player(0)), additional_targets: vec![Target::Player(1)], x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!((cards(&g, 0) - held, on_board(&g, bear)), (2, false));
}

#[test]
fn arni_metalbrow() {
    let mut g = pod(2);
    let arni = ready(&mut g, 0, catalog::arni_metalbrow());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::mountain());
    }
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear])]);
    assert!(attack(&mut g, arni, 1));
    assert!(on_board(&g, bear) && tapped(&g, bear) && in_hand(&g, 0, giant), "{}", asked(&g));
    combat(&mut g);
    assert_eq!(life(&g, 1), 15);
}

#[test]
fn quarantine_field() {
    let mut g = pod(2);
    let ids = [ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::sol_ring())];
    let card = hand(&mut g, 0, catalog::quarantine_field());
    assert!(cast_x(&mut g, card, &[], Some(2), None));
    assert!(ids.iter().all(|&id| exiled(&g, id)));
    destroy(&mut g, card);
    assert!(ids.iter().all(|&id| on_board(&g, id)));
}

#[test]
fn emeria_shepherd() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::emeria_shepherd());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    script(&mut g, [yes(), yes()]);
    enters(&mut g, 0, catalog::forest());
    assert!(in_hand(&g, 0, ring), "{}", asked(&g));
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), yes()]);
    enters(&mut g, 0, catalog::plains());
    assert!(on_board(&g, wurm), "{}", asked(&g));
}

#[test]
fn crown_of_awe() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let kin = ready(&mut g, 1, catalog::elvish_visionary());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let crown = cast(&mut g, catalog::crown_of_awe(), &[perm(elf)]);
    let safe = |g: &GameState, id| has(g, id, Keyword::Protection(Color::Red)) && has(g, id, Keyword::Protection(Color::Black));
    assert!(safe(&g, elf) && !safe(&g, kin));
    assert!(activate(&mut g, crown, 0, &[]));
    assert!(safe(&g, elf) && safe(&g, kin) && !safe(&g, bear));
}

#[test]
fn seraph() {
    let mut g = pod(2);
    let seraph = ready(&mut g, 0, catalog::seraph());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, seraph, 1));
    assert!(block_flier(&mut g, bear, seraph));
    combat(&mut g);
    assert!(in_graveyard(&g, 1, bear));
    until(&mut g, 0, TurnStep::End);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
    destroy(&mut g, seraph);
    assert!(!on_board(&g, bear));
}

/// Blocks as if the blocker had reach.
fn block_flier(g: &mut GameState, blocker: CardId, attacker: CardId) -> bool {
    use crabomination::effect::{Duration, Effect, Selector};
    let reach = Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Reach, duration: Duration::EndOfTurn };
    resolve(g, &reach, blocker, 1);
    block(g, &[(blocker, attacker)])
}

#[test]
fn titan_of_industry() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::titan_of_industry());
    let did = usize::from(life(&g, 0) == 25) + tokens(&g, 0).len() + g.battlefield.iter().filter(|c| c.counter_count(CounterType::Shield) > 0).count();
    assert_eq!(did, 2, "{}", asked(&g));
}

#[test]
fn genju_of_the_falls() {
    let mut g = pod(2);
    let island = ready(&mut g, 0, catalog::island());
    let genju = cast(&mut g, catalog::genju_of_the_falls(), &[perm(island)]);
    assert!(activate(&mut g, genju, 0, &[]));
    assert_eq!((pt(&g, island), flying(&g, island)), ((3, 2), true));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::stone_rain(), &[perm(island)]);
    assert!(in_hand(&g, 0, genju), "{}", asked(&g));
}

#[test]
fn deathgorge_scavenger() {
    for (food, gained, power) in [(catalog::grizzly_bears(), 2, 3), (catalog::opt(), 0, 4)] {
        let mut g = pod(2);
        let id = bury(&mut g, 1, food);
        script(&mut g, [yes()]);
        let dino = enters(&mut g, 0, catalog::deathgorge_scavenger());
        assert_eq!((exiled(&g, id), life(&g, 0) - 20, pt(&g, dino).0), (true, gained, power), "{}", asked(&g));
    }
}

#[test]
fn support_mission() {
    let mut g = pod(2);
    let mission = ready(&mut g, 0, catalog::support_mission());
    let a = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((pt(&g, a), count(&g, mission, CounterType::Quest)), ((3, 3), 1));
    put(&mut g, mission, CounterType::Quest, 3);
    let b = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, b), (4, 4));
}

#[test]
fn morphling() {
    let mut g = pod(2);
    let shifter = ready(&mut g, 0, catalog::morphling());
    g.battlefield_find_mut(shifter).unwrap().tapped = true;
    for i in 0..5 {
        assert!(activate(&mut g, shifter, i, &[]));
    }
    assert!(!tapped(&g, shifter) && flying(&g, shifter) && has(&g, shifter, Keyword::Shroud));
    assert_eq!(pt(&g, shifter), (3, 3));
    for _ in 0..2 {
        assert!(activate(&mut g, shifter, 3, &[]));
    }
    assert_eq!(pt(&g, shifter), (5, 1));
}

#[test]
fn torrent_of_lava() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    announce_x(&mut g, 0, catalog::torrent_of_lava(), &[], Some(3));
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!((on_board(&g, bear), g.battlefield_find(wurm).unwrap().damage, g.battlefield_find(angel).unwrap().damage), (false, 3, 0));
}

#[test]
fn sauron_the_lidless_eye() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let sauron = enters(&mut g, 0, catalog::sauron_the_lidless_eye());
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    assert!(activate(&mut g, sauron, 0, &[]));
    assert_eq!((pt(&g, wurm), pt(&g, sauron), life(&g, 1), life(&g, 2)), ((8, 4), (6, 4), 18, 18));
}

#[test]
fn huatli_dinosaur_knight() {
    let mut g = pod(2);
    let huatli = walker(&mut g, 0, catalog::huatli_dinosaur_knight(), 4);
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let mut grown = g.clone();
    assert!(loyalty(&mut grown, huatli, 0, Some(perm(maw))));
    assert_eq!(pt(&grown, maw), (8, 8));
    g.priority.player_with_priority = 0;
    assert!(loyalty(&mut g, huatli, 1, Some(perm(maw))));
    settle(&mut g);
    assert!(!on_board(&g, wurm) && g.battlefield_find(maw).unwrap().damage == 0);
}

#[test]
fn haven_of_the_spirit_dragon() {
    let mut g = pod(2);
    let haven = ready(&mut g, 0, catalog::haven_of_the_spirit_dragon());
    let ugin = bury(&mut g, 0, catalog::ugin_the_spirit_dragon());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g.clone(), haven, 2, &[perm(bear)]));
    assert!(activate(&mut g, haven, 2, &[perm(ugin)]));
    assert!(in_hand(&g, 0, ugin) && !on_board(&g, haven));
}

#[test]
fn bringer_of_the_red_dawn() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(wurm).unwrap().tapped = true;
    ready(&mut g, 0, catalog::bringer_of_the_red_dawn());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((g.battlefield_find(wurm).unwrap().controller, tapped(&g, wurm)), (0, false), "{}", asked(&g));
}

#[test]
fn wormfang_drake() {
    let mut g = pod(2);
    let alone = enters(&mut g, 0, catalog::wormfang_drake());
    assert!(!on_board(&g, alone));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    let drake = enters(&mut g, 0, catalog::wormfang_drake());
    assert!(on_board(&g, drake) && exiled(&g, bear), "{}", asked(&g));
    destroy(&mut g, drake);
    assert!(on_board(&g, bear));
}

#[test]
fn trigon_of_infestation() {
    let mut g = pod(2);
    let trigon = enters(&mut g, 0, catalog::trigon_of_infestation());
    assert_eq!(count(&g, trigon, CounterType::Charge), 3);
    g.clear_sickness(trigon);
    assert!(activate(&mut g, trigon, 1, &[]));
    assert!(has(&g, tokens(&g, 0)[0], Keyword::Infect) && count(&g, trigon, CounterType::Charge) == 2);
    g.battlefield_find_mut(trigon).unwrap().tapped = false;
    assert!(activate(&mut g, trigon, 0, &[]));
    assert_eq!(count(&g, trigon, CounterType::Charge), 3);
}

#[test]
fn restless_bivouac() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::restless_bivouac());
    let index = catalog::restless_bivouac().activated_abilities.len() - 1;
    assert!(activate(&mut g, land, index, &[]));
    assert_eq!(pt(&g, land), (2, 2));
    assert!(attack(&mut g, land, 1));
    assert_eq!(pt(&g, land), (3, 3));
}

#[test]
fn estrids_invocation() {
    let mut g = pod(2);
    let anthem = ready(&mut g, 0, catalog::glorious_anthem());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let copy = cast_copy(&mut g, catalog::estrids_invocation(), anthem);
    assert_eq!((name(&g, copy), pt(&g, bear)), ("Glorious Anthem", (4, 4)));
    let propaganda = ready(&mut g, 0, catalog::propaganda());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![propaganda])]);
    upkeep(&mut g, 0);
    assert_eq!((name(&g, copy), pt(&g, bear)), ("Propaganda", (3, 3)), "{}", asked(&g));
}

#[test]
fn riptide_shapeshifter() {
    let mut g = pod(2);
    let shifter = ready(&mut g, 0, catalog::riptide_shapeshifter());
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::CreatureType(crabomination::card::CreatureType::Wurm)]);
    assert!(activate(&mut g, shifter, 0, &[]));
    assert!(on_board(&g, wurm) && !on_board(&g, shifter), "{}", asked(&g));
}

#[test]
fn hexplate_wallbreaker() {
    let mut g = pod(2);
    let breaker = enters(&mut g, 0, catalog::hexplate_wallbreaker());
    let rebel = tokens(&g, 0)[0];
    assert_eq!((g.battlefield_find(breaker).unwrap().attached_to, pt(&g, rebel)), (Some(rebel), (4, 4)));
    g.clear_sickness(rebel);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert!(attack(&mut g, rebel, 1));
    assert!(!tapped(&g, rebel));
    while g.step != TurnStep::BeginCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(attack(&mut g, rebel, 1));
    assert!(tapped(&g, rebel), "not the first combat of the turn");
}

#[test]
fn lord_skitters_blessing() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::lord_skitters_blessing());
    assert_eq!(pt(&g, bear), (3, 3));
    let held = cards(&g, 0);
    begin(&mut g, 0, TurnStep::Draw);
    assert_eq!((life(&g, 0), cards(&g, 0) - held), (19, 1));
    destroy(&mut g, bear);
    begin(&mut g, 0, TurnStep::Draw);
    assert_eq!(life(&g, 0), 19);
}

#[test]
fn thunderscape_battlemage() {
    let mut g = pod(2);
    for _ in 0..2 {
        hand(&mut g, 1, catalog::forest());
    }
    let anthem = ready(&mut g, 1, catalog::glorious_anthem());
    let card_id = hand(&mut g, 0, catalog::thunderscape_battlemage());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKickers { card_id, kickers: vec![0, 1], target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 1), on_board(&g, anthem)), (0, false));
}

#[test]
fn infected_vermin() {
    let mut g = pod(2);
    let rat = ready(&mut g, 0, catalog::infected_vermin());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(!activate(&mut g, rat, 1, &[]));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    assert!(activate(&mut g, rat, 1, &[]));
    settle(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1), on_board(&g, rat), g.battlefield_find(wurm).unwrap().damage), (17, 17, false, 3));
}

#[test]
fn goblin_dark_dwellers() {
    let mut g = pod(2);
    let spell = bury(&mut g, 0, catalog::divination());
    let held = cards(&g, 0);
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::goblin_dark_dwellers());
    assert_eq!((exiled(&g, spell), cards(&g, 0) - held), (true, 2), "{}", asked(&g));
}

#[test]
fn super_skrull() {
    let mut g = pod(2);
    let skrull = ready(&mut g, 0, catalog::super_skrull());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(activate(&mut g, skrull, 0, &[]) && activate(&mut g, skrull, 1, &[]));
    assert_eq!((pt(&g, skrull), pt(&g, tokens(&g, 0)[0])), ((8, 9), (0, 4)));
    assert!(activate(&mut g, skrull, 2, &[perm(giant)]));
    settle(&mut g);
    assert!(!on_board(&g, giant));
}

#[test]
fn death_in_heaven() {
    let mut g = pod(2);
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    let opt = bury(&mut g, 1, catalog::opt());
    let saga = enters(&mut g, 0, catalog::death_in_heaven());
    assert!(exiled(&g, bear) && exiled(&g, opt), "an opponent's");
    chapter(&mut g, saga, 3);
    assert!(g.battlefield_find(bear).is_some_and(|c| c.controller == 0 && c.face_down));
    assert!(!on_board(&g, opt));
}

#[test]
fn master_of_winds() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    let sphinx = enters(&mut g, 0, catalog::master_of_winds());
    assert_eq!(cards(&g, 0) - held, 1);
    script(&mut g, [yes(), DecisionAnswer::Mode(0)]);
    cast(&mut g, catalog::opt(), &[]);
    assert!(matches!(pt(&g, sphinx), (4, 1) | (1, 4)), "{}", asked(&g));
}

#[test]
fn higure_the_still_wind() {
    let mut g = pod(2);
    let higure = ready(&mut g, 0, catalog::higure_the_still_wind());
    let ninja = g.add_card_to_library(0, catalog::ninja_of_the_deep_hours());
    assert!(activate(&mut g, higure, 0, &[perm(higure)]));
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, higure, 1));
    assert!(!block(&mut g, &[(wall, higure)]));
    script(&mut g, [yes(), DecisionAnswer::Search(Some(ninja))]);
    combat(&mut g);
    assert!(in_hand(&g, 0, ninja), "{}", asked(&g));
}

#[test]
fn corpse_cobble() {
    let mut g = pod(2);
    let ids = [ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears())];
    let card_id = hand(&mut g, 0, catalog::corpse_cobble());
    flood(&mut g, 0);
    // How many is the cast's X.
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: Some(2) }).unwrap();
    drain_stack(&mut g);
    assert!(ids.iter().all(|&id| in_graveyard(&g, 0, id)));
    let zombie = tokens(&g, 0);
    assert_eq!(zombie.iter().map(|&t| (pt(&g, t), has(&g, t, Keyword::Menace))).collect::<Vec<_>>(), [((8, 8), true)], "{}", asked(&g));
}

#[test]
fn whirlpool_drake() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 0, catalog::craw_wurm());
    }
    let drake = enters(&mut g, 0, catalog::whirlpool_drake());
    assert_eq!((cards(&g, 0), g.players[0].library.len()), (3, 10));
    destroy(&mut g, drake);
    assert_eq!(cards(&g, 0), 3);
}

#[test]
fn endling() {
    let mut g = pod(2);
    let endling = ready(&mut g, 0, catalog::endling());
    for i in 0..3 {
        assert!(activate(&mut g, endling, i, &[]));
    }
    assert!(has(&g, endling, Keyword::Menace) && has(&g, endling, Keyword::Deathtouch));
    destroy(&mut g, endling);
    assert_eq!(pt(&g, endling), (4, 4));
}

#[test]
fn batroc_the_leaper() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::batroc_the_leaper());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellMultikicked { card_id, times: 2, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!(pt(&g, card_id), (4, 4));
    assert!(!on_board(&g, bear) || life(&g, 1) == 16);
}

#[test]
fn phyrexian_totem() {
    let mut g = pod(2);
    let totem = ready(&mut g, 0, catalog::phyrexian_totem());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::swamp());
    }
    assert!(activate(&mut g, totem, 1, &[]));
    assert_eq!(pt(&g, totem), (5, 5));
    cast_by(&mut g, 1, catalog::shock(), &[perm(totem)]);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 2);
}

#[test]
fn increasing_ambition() {
    let mut g = pod(2);
    let ids = [catalog::craw_wurm(), catalog::sol_ring()].map(|d| g.add_card_to_library(0, d));
    let card_id = bury(&mut g, 0, catalog::increasing_ambition());
    flood(&mut g, 0);
    script(&mut g, ids.map(|id| DecisionAnswer::Search(Some(id))));
    g.perform_action(GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(ids.iter().all(|&id| in_hand(&g, 0, id)) && exiled(&g, card_id), "{}", asked(&g));
}

#[test]
fn ghitu_amplifier() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::ghitu_amplifier());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 1, bear));
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(pt(&g, card_id), (3, 2));
}

#[test]
fn rune_of_speed() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blade = ready(&mut g, 0, catalog::bonesplitter());
    cast(&mut g, catalog::rune_of_speed(), &[perm(blade)]);
    assert_eq!((cards(&g, 0) - held, pt(&g, bear)), (1, (2, 2)));
    assert!(equip(&mut g, blade, bear));
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Haste)), ((5, 2), true));
}

#[test]
fn collective_override() {
    let mut g = pod(2);
    let bears: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(bears[0], 0), (bears[1], 0)]));
    let held = cards(&g, 0);
    let card = hand(&mut g, 0, catalog::collective_override());
    assert!(cast_x(&mut g, card, &[], None, Some(1)));
    assert!(cards(&g, 0) - held == 2 || tokens(&g, 0).len() == 2);
    assert!(tokens(&g, 0).iter().all(|&t| g.battlefield_find(t).unwrap().definition.card_types.contains(&CardType::Artifact)));
}
