//! The mechanics the fewest tests name, asked questions: forecast, aura swap, ripple, epic, recover, gravestorm, sunburst, offering,
//! graft, provoke, cipher, champion, transfigure, fortify.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

/// CR 702.57b: once a turn, in its owner's upkeep; a Pithing Needle knows the card by name wherever it is.
#[test]
fn cr_702_57_a_forecast_under_a_needle() {
    let mut g = pod(2);
    let sky = hand(&mut g, 0, catalog::skyscribing());
    assert!(!activate(&mut g, sky, 0, &[]), "not in a main phase");
    upkeep(&mut g, 1);
    assert!(!activate(&mut g, sky, 0, &[]), "not in another's upkeep");
    upkeep(&mut g, 0);
    assert!(activate(&mut g, sky, 0, &[]));
    assert!(!activate(&mut g, sky, 0, &[]), "once");
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 1));
    script(&mut g, [DecisionAnswer::NamedCard("Skyscribing".into())]);
    enters(&mut g, 1, catalog::pithing_needle());
    upkeep(&mut g, 0);
    assert!(!activate(&mut g, sky, 0, &[]), "named");
}

/// CR 702.65a / 701.12a: an Aura that can't go on the host isn't swapped in, and the Wings stay.
#[test]
fn cr_702_65_a_swap_the_host_refuses() {
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::white_knight());
    let wings = cast(&mut g, catalog::arcanum_wings(), &[perm(knight)]);
    let grip = hand(&mut g, 0, catalog::unholy_strength());
    assert!(activate(&mut g, wings, 0, &[]));
    assert!(on_board(&g, wings) && in_hand(&g, 0, grip), "protection from black");
    let rancor = hand(&mut g, 0, catalog::rancor());
    script(&mut g, [DecisionAnswer::Cards(vec![rancor])]);
    assert!(activate(&mut g, wings, 0, &[]));
    assert!(in_hand(&g, 0, wings) && on_board(&g, rancor) && !flying(&g, knight));
    assert_eq!(pt(&g, knight), (4, 2));
}

/// A rippled spell is cast: it ripples again, and storm-like counts see it.
#[test]
fn cr_702_60_a_rippled_spell_is_cast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::young_pyromancer());
    let flames: Vec<_> = (0..2).map(|_| on_top(&mut g, 0, catalog::surging_flame())).collect();
    script(&mut g, [yes(), DecisionAnswer::Cards(flames), yes(), yes()]);
    cast(&mut g, catalog::surging_flame(), &[Target::Player(1)]);
    assert_eq!(tokens(&g, 0).len(), 3, "three casts: {}", asked(&g));
}

/// CR 702.50a: no more spells, though abilities go on; the copies aren't cast.
#[test]
fn cr_702_50_an_epic_life() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::young_pyromancer());
    let bears = g.add_card_to_library(1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Search(Some(bears))]);
    cast(&mut g, catalog::eternal_dominion(), &[Target::Player(1)]);
    assert!(on_board(&g, bears));
    assert_eq!(tokens(&g, 0).len(), 1);
    assert!(!may_cast(&g, 0, catalog::opt(), &[]));
    let angel = g.add_card_to_library(1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Search(Some(angel))]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(on_board(&g, angel) && g.battlefield_find(angel).unwrap().controller == 0, "{}", asked(&g));
    assert_eq!(tokens(&g, 0).len(), 1, "a copy isn't cast");
}

/// CR 702.59a: "a creature is put into your graveyard": yours by ownership, whoever controlled it, and a token too.
#[test]
fn cr_702_59_whose_creature_is_recovered_for() {
    for case in ["mine, stolen", "theirs, stolen", "token"] {
        let mut g = pod(2);
        let harvest = bury(&mut g, 0, catalog::grim_harvest());
        let it = match case {
            "mine, stolen" => {
                let it = ready(&mut g, 0, catalog::grizzly_bears());
                g.active_player_idx = 1;
                cast_by(&mut g, 1, catalog::control_magic(), &[perm(it)]);
                g.active_player_idx = 0;
                it
            }
            "theirs, stolen" => {
                let it = ready(&mut g, 1, catalog::grizzly_bears());
                cast(&mut g, catalog::control_magic(), &[perm(it)]);
                it
            }
            _ => {
                cast(&mut g, catalog::raise_the_alarm(), &[]);
                tokens(&g, 0)[0]
            }
        };
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        destroy(&mut g, it);
        assert_eq!(in_hand(&g, 0, harvest), case != "theirs, stolen", "{case}");
    }
}

/// CR 702.69a: every permanent, tokens and lands with them, whoever owned it; a Rest in Peace leaves none.
#[test]
fn cr_702_69_a_bitter_ordeal() {
    for rip in [false, true] {
        let mut g = pod(2);
        let dead = [
            ready(&mut g, 0, catalog::forest()),
            ready(&mut g, 1, catalog::grizzly_bears()),
            ready(&mut g, 1, catalog::sol_ring()),
        ];
        cast(&mut g, catalog::raise_the_alarm(), &[]);
        if rip {
            enters(&mut g, 0, catalog::rest_in_peace());
        }
        let token = tokens(&g, 0)[0];
        for it in dead.into_iter().chain([token]) {
            destroy(&mut g, it);
        }
        announce(&mut g, 0, catalog::bitter_ordeal(), &[Target::Player(1)]);
        while g.stack.len() > 1 && !matches!(g.stack.last(), Some(crabomination::game::StackItem::Spell { .. })) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let copies = g.stack.iter().filter(|s| matches!(s, crabomination::game::StackItem::Spell { .. })).count();
        assert_eq!(copies, if rip { 1 } else { 5 }, "rest in peace: {rip}");
    }
}

fn pay(g: &mut GameState, colors: &[Color], generic: u32) {
    g.players[0].mana_pool.empty();
    for &c in colors {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(generic);
}

/// `card` cast from the hand off exactly the pool there is.
fn cast_exactly(g: &mut GameState, card: CardId) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok();
    drain_stack(g);
    ok
}

/// CR 702.44a / 707.5: a Clone that enters as an Etched Oracle has its sunburst, and counts the mana spent on the Clone.
#[test]
fn cr_702_44_a_clone_catches_the_sun() {
    let mut g = pod(2);
    let oracle = ready(&mut g, 0, catalog::etched_oracle());
    plus(&mut g, oracle, 4);
    let clone = hand(&mut g, 0, catalog::clone_card());
    pay(&mut g, &[Color::Blue, Color::White, Color::Red], 1);
    script(&mut g, [DecisionAnswer::Cards(vec![oracle])]);
    assert!(cast_exactly(&mut g, clone));
    assert_eq!(count(&g, clone, PLUS), 3, "{}", asked(&g));
}

/// CR 707.5 / 616.1c: what a Clone copies "enters with" them too, however it enters.
#[test]
fn cr_707_5_a_clone_enters_with_what_it_copies() {
    let models = [
        (catalog::triskelion(), PLUS, 3),
        (catalog::arcbound_worker(), PLUS, 1),
        (catalog::cytoplast_root_kin(), PLUS, 4),
        (catalog::blastoderm(), CounterType::Fade, 3),
        (catalog::scab_clan_mauler(), PLUS, 2),
    ];
    for (def, kind, n) in models {
        for cast_it in [true, false] {
            let mut g = pod(2);
            cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
            let model = ready(&mut g, 1, def.clone());
            plus(&mut g, model, 9);
            script(&mut g, [DecisionAnswer::Cards(vec![model])]);
            let clone = if cast_it { cast(&mut g, catalog::clone_card(), &[]) } else { enters(&mut g, 0, catalog::clone_card()) };
            assert_eq!(count(&g, clone, kind), n, "{}, cast: {cast_it}", def.name);
        }
    }
}

/// CR 702.44a: charge counters, unless it is entering as a creature: with a March of the Machines it is.
#[test]
fn cr_702_44_arrows_on_the_march() {
    for march in [false, true] {
        let mut g = pod(2);
        if march {
            ready(&mut g, 1, catalog::march_of_the_machines());
        }
        let arrows = hand(&mut g, 0, catalog::infused_arrows());
        pay(&mut g, &[Color::Blue, Color::White, Color::Red], 1);
        assert!(cast_exactly(&mut g, arrows));
        let (charge, plus) = (count(&g, arrows, CounterType::Charge), count(&g, arrows, PLUS));
        assert_eq!((charge, plus), if march { (0, 3) } else { (3, 0) });
    }
}

/// CR 702.48b: the Moonfolk's mana cost comes off, colors against colors; what is over pays generic.
#[test]
fn cr_702_48_a_moonfolk_offered() {
    let mut g = pod(2);
    let meloku = ready(&mut g, 0, catalog::meloku_the_clouded_mirror()); // {4}{U}
    let patron = hand(&mut g, 0, catalog::patron_of_the_moon()); // {5}{U}{U}
    upkeep(&mut g, 1);
    let offer = |g: &mut GameState, blue: u32, generic: u32| {
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Blue, blue);
        g.players[0].mana_pool.add_colorless(generic);
        g.priority.player_with_priority = 0;
        let cast = GameAction::CastSpellAlternative { card_id: patron, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
        let ok = g.perform_action(cast).is_ok();
        drain_stack(g);
        ok
    };
    assert!(!offer(&mut g, 0, 2) && on_board(&g, meloku));
    assert!(offer(&mut g, 1, 1), "any time you could cast an instant, for {{1}}{{U}}");
    assert!(on_board(&g, patron) && in_graveyard(&g, 0, meloku));
}

/// CR 702.58a: a graft creature with none left moves none; one that entered may take from several.
#[test]
fn cr_702_58_grafts_onto_an_arrival() {
    let mut g = pod(2);
    let a = enters(&mut g, 0, catalog::simic_initiate());
    let b = enters(&mut g, 0, catalog::aquastrand_spider());
    assert_eq!((count(&g, a, PLUS), count(&g, b, PLUS)), (1, 2));
    script(&mut g, vec![yes(); 4]);
    let bears = enters(&mut g, 1, catalog::grizzly_bears());
    assert_eq!(count(&g, bears, PLUS), 2, "theirs too");
    assert!(!on_board(&g, a), "a 0/0 now");
    assert_eq!(count(&g, b, PLUS), 1);
}

/// CR 702.39a: a provoked creature is untapped and blocks if able, though it was tapped as attackers were declared.
#[test]
fn cr_702_39_provoked_out_of_its_rest() {
    let mut g = pod(2);
    let goblin = ready(&mut g, 0, catalog::goblin_grappler());
    let ogre = ready(&mut g, 1, catalog::hill_giant());
    g.battlefield_find_mut(ogre).unwrap().tapped = true;
    script(&mut g, [yes(), DecisionAnswer::Target(perm(ogre))]);
    assert!(attack(&mut g, goblin, 1));
    assert!(!tapped(&g, ogre), "{}", asked(&g));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err());
    assert!(block(&mut g, &[(ogre, goblin)]));
}

/// CR 702.99b: a creature that isn't yours to encode, or none, leaves the card in the graveyard; the copy is cast each time it connects.
#[test]
fn cr_702_99_an_encoded_hand() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    let spell = cast(&mut g, catalog::hands_of_binding(), &[perm(theirs)]);
    assert!(in_graveyard(&g, 0, spell), "no creature of mine");
    ready(&mut g, 0, catalog::young_pyromancer());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bears, 1);
    script(&mut g, [yes()]);
    let spell = cast(&mut g, catalog::hands_of_binding(), &[perm(theirs)]);
    assert!(exiled(&g, spell), "{}", asked(&g));
    assert_eq!(tokens(&g, 0).len(), 1);
    script(&mut g, vec![yes(); 3]);
    assert!(attack(&mut g, bears, 1));
    combat(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2, "the copy is cast: {}", asked(&g));
}

/// CR 607.2a: a champion gone before its first trigger resolves has nothing to save: its controller keeps the Elemental.
#[test]
fn cr_702_72_a_champion_that_left_early() {
    let mut g = pod(2);
    let goblin = ready(&mut g, 0, catalog::air_elemental());
    let nova = announce(&mut g, 0, catalog::nova_chaser(), &[]);
    while !on_board(&g, nova) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    announce(&mut g, 1, catalog::unsummon(), &[perm(nova)]);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, nova) && on_board(&g, goblin), "{}", asked(&g));
}

/// ... and one that can champion nothing is sacrificed.
#[test]
fn cr_702_72_a_champion_of_nobody() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let nova = cast(&mut g, catalog::nova_chaser(), &[]);
    assert!(in_graveyard(&g, 0, nova));
}

/// CR 702.71a: the mana value is the Fleshwrither's as it was sacrificed: a copy of it is 4 too, and only a sorcery's time will do.
#[test]
fn cr_702_71_a_transfigured_copy() {
    let mut g = pod(2);
    let flesh = ready(&mut g, 0, catalog::fleshwrither());
    let clone = cast_copy(&mut g, catalog::clone_card(), flesh);
    g.clear_sickness(clone);
    let angel = g.add_card_to_library(0, catalog::serra_angel());
    let nek = g.add_card_to_library(0, catalog::nekrataal());
    upkeep(&mut g, 0);
    assert!(!activate(&mut g, clone, 0, &[]));
    g.step = TurnStep::PreCombatMain;
    script(&mut g, [DecisionAnswer::Search(Some(angel)), DecisionAnswer::Search(Some(nek))]);
    assert!(activate(&mut g, clone, 0, &[]));
    assert!(!on_board(&g, angel) && in_graveyard(&g, 0, clone), "{}", asked(&g));
}

/// CR 702.67: a Garrison stays on a land that is a creature, and goes when it stops being a land's Fortification.
#[test]
fn cr_702_67_a_garrisoned_manland() {
    let mut g = pod(2);
    let vale = ready(&mut g, 0, catalog::mutavault());
    let garrison = ready(&mut g, 0, catalog::darksteel_garrison());
    flood(&mut g, 0);
    assert!(g.perform_action(GameAction::Equip { equipment: garrison, target: vale }).is_ok() || activate(&mut g, garrison, 0, &[perm(vale)]));
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(garrison).unwrap().attached_to, Some(vale));
    assert!(has(&g, vale, Keyword::Indestructible));
    assert!(activate(&mut g, vale, 1, &[]));
    settle(&mut g);
    assert_eq!(g.battlefield_find(garrison).unwrap().attached_to, Some(vale), "still a land");
    destroy(&mut g, vale);
    assert!(on_board(&g, vale));
}

/// CR 616.1f / 614.12: what it became a copy of asks its own price before it is there, and says whose it is.
#[test]
fn cr_616_1f_a_copy_pays_its_way_in() {
    for pays in [true, false] {
        let mut g = pod(2);
        let vale = ready(&mut g, 1, catalog::lotus_vale());
        let lands: Vec<_> = (0..if pays { 2 } else { 1 }).map(|_| ready(&mut g, 0, catalog::forest())).collect();
        let vesuva = hand(&mut g, 0, catalog::vesuva());
        script(&mut g, [DecisionAnswer::Cards(vec![vale])]);
        g.perform_action(GameAction::PlayLand(vesuva)).unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, vesuva), pays, "{}", asked(&g));
        assert!(lands.iter().all(|&l| on_board(&g, l) != pays));
        if !pays {
            let c = g.players[0].graveyard.iter().find(|c| c.id == vesuva).expect("in the graveyard");
            assert_eq!(c.definition.name, "Vesuva");
        }
    }
}

#[test]
fn cr_616_1f_a_metamorph_as_a_mox_diamond() {
    let mut g = pod(2);
    let mox = ready(&mut g, 1, catalog::mox_diamond());
    let meta = cast_copy(&mut g, catalog::phyrexian_metamorph(), mox);
    assert!(in_graveyard(&g, 0, meta), "no land to discard");
    let swamp = hand(&mut g, 0, catalog::swamp());
    script(&mut g, [DecisionAnswer::Cards(vec![mox]), yes()]);
    let meta = cast(&mut g, catalog::phyrexian_metamorph(), &[]);
    assert!(on_board(&g, meta) && in_graveyard(&g, 0, swamp), "{}", asked(&g));
}

#[test]
fn cr_616_1f_a_clone_of_xantcha_is_an_opponent_s() {
    for cast_it in [true, false] {
        let mut g = pod(2);
        let xantcha = ready(&mut g, 0, catalog::xantcha_sleeper_agent());
        script(&mut g, [DecisionAnswer::Cards(vec![xantcha])]);
        let clone = if cast_it { cast(&mut g, catalog::clone_card(), &[]) } else { enters(&mut g, 0, catalog::clone_card()) };
        assert_eq!(g.battlefield_find(clone).expect("two legends, two controllers").controller, 1, "cast: {cast_it}");
    }
}

/// CR 404.2: "put into **your** graveyard" is a card's owner's, whoever controlled the permanent: each watcher hears its owner's
/// stolen creature die, and not a stolen one of somebody else's.
#[test]
fn cr_404_2_whose_graveyard_it_went_to() {
    let watchers = [
        catalog::angelic_renewal(),
        catalog::athreos_god_of_passage(),
        catalog::colfenors_urn(),
        catalog::enduring_renewal(),
        catalog::field_of_souls(),
        catalog::jinxed_ring(),
        catalog::magus_of_the_bridge(),
        catalog::mortuary(),
        catalog::nim_deathmantle(),
        catalog::pias_revolution(),
        catalog::prowess_of_the_fair(),
        catalog::purgatory(),
        catalog::scrapheap(),
        catalog::shirei_shizos_caretaker(),
        catalog::sigil_of_the_new_dawn(),
        catalog::soulcatchers_aerie(),
        catalog::ultron_the_annihilator(),
        catalog::ultrons_auxiliary(),
        catalog::bridge_from_below(),
        catalog::nether_traitor(),
        catalog::garzas_assassin(),
        catalog::krovikan_rot(),
        catalog::icefall(),
        catalog::resize(),
        catalog::controvert(),
    ];
    let mut wrong = vec![];
    for def in watchers {
        let (name, buried) = (def.name, ["Bridge from Below", "Nether Traitor", "Garza's Assassin", "Krovikan Rot", "Icefall", "Resize", "Controvert"].contains(&def.name));
        let victim = match name {
            "Colfenor's Urn" => catalog::craw_wurm(),
            "Pia's Revolution" | "Scrapheap" | "Ultron the Annihilator" | "Ultron's Auxiliary" => catalog::ornithopter(),
            "Soulcatchers' Aerie" => catalog::suntail_hawk(),
            _ => catalog::llanowar_elves(),
        };
        for mine in [true, false] {
            let mut g = pod(2);
            let watcher = if buried { bury(&mut g, 0, def.clone()) } else { ready(&mut g, 0, def.clone()) };
            let it = ready(&mut g, usize::from(!mine), victim.clone());
            // Under the other player's control.
            g.battlefield_find_mut(it).unwrap().controller = usize::from(mine);
            flood(&mut g, 0);
            let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
            let ctx = crabomination::game::effects::EffectContext::for_spell(1, Some(perm(it)), 0, 0);
            let ev = g.resolve_effect(&destroy, &ctx).unwrap();
            g.dispatch_triggers_for_events(&ev);
            let heard = g.stack.iter().any(|s| matches!(s, crabomination::game::StackItem::Trigger { source, .. } if *source == watcher));
            // The Bridge's other half hears a creature that went to an opponent's.
            if heard != mine && (mine || !name.contains("Bridge")) {
                wrong.push(format!("{name}, {}", if mine { "deaf to its owner's" } else { "heard another's" }));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// CR 712.14: entering back face up isn't transforming; "or enters transformed" is a clause of its own.
#[test]
fn cr_712_14_what_enters_transformed_didn_t_transform() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cult_of_the_waxing_moon());
    ready(&mut g, 0, catalog::corruption_of_towashi());
    let fable = ready(&mut g, 0, catalog::fable_of_the_mirror_breaker());
    script(&mut g, [yes()]);
    resolve(&mut g, &crabomination::effect::Effect::ExileSelfReturnTransformed, fable, 0);
    assert_eq!(name(&g, fable), "Reflection of Kiki-Jiki");
    assert_eq!((named(&g, "Wolf"), cards(&g, 0)), (0, 1), "{}", asked(&g));
    // One that turns does both.
    let master = ready(&mut g, 0, catalog::huntmaster_of_the_fells());
    resolve(&mut g, &crabomination::effect::Effect::Transform { what: crabomination::effect::Selector::This }, master, 0);
    assert_eq!(named(&g, "Wolf"), 1);
}

/// CR 715.3b: an Adventure has none of the creature's text, its cost reduction neither.
#[test]
fn cr_715_3b_an_adventure_pays_its_own_price() {
    let mut g = pod(2);
    for _ in 0..3 {
        bury(&mut g, 0, catalog::opt());
    }
    let it = hand(&mut g, 0, catalog::hearth_elemental());
    let stoke = |g: &mut GameState, generic: u32| {
        pay(g, &[Color::Red], generic);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastAdventure { card_id: it, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(!stoke(&mut g.clone(), 0), "{{1}}{{R}}, whatever the graveyard holds");
    assert!(stoke(&mut g.clone(), 1));
    pay(&mut g, &[Color::Red], 2);
    assert!(cast_exactly(&mut g, it), "the creature costs {{3}} less");
}
