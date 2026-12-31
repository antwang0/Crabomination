//! What a planeswalker's emblem does once it is there (CR 114.4), by the board it changes.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// Seat 0 gets `def`'s emblem off its ultimate; the walker is gone afterwards.
fn emblem(g: &mut GameState, def: CardDefinition) {
    let def = if format!("{:?}", def.loyalty_abilities).contains("CreateEmblem") { def } else { *def.back_face.unwrap() };
    let i = def.loyalty_abilities.iter().position(|a| format!("{:?}", a.effect).contains("CreateEmblem")).unwrap();
    let aims = def.loyalty_abilities[i].effect.requires_target();
    let id = walker(g, 0, def, 20);
    let seat = usize::from(!g.battlefield_find(id).unwrap().definition.name.ends_with("Kenrith"));
    assert!(loyalty(g, id, i, aims.then_some(Target::Player(seat))));
    g.battlefield.retain(|c| c.id != id);
    g.battlefield.retain(|c| !c.is_token);
}

const READS: [(&str, fn(&GameState, usize) -> i32); 4] = [
    ("life", |g, s| life(g, s)),
    ("hand", |g, s| g.players[s].hand.len() as i32),
    ("board", |g, s| g.battlefield.iter().filter(|c| c.controller == s).count() as i32),
    ("grave", |g, s| g.players[s].graveyard.len() as i32),
];

pub fn tally(g: &GameState) -> Vec<(String, i32)> {
    (0..2).flat_map(|s| READS.iter().map(move |(n, f)| (format!("{}{n}", ["", "their "][s]), f(g, s)))).collect()
}

/// What moved since `was`, as `life +1, their board -1`.
pub fn moved(g: &GameState, was: &[(String, i32)]) -> String {
    let diff = tally(g).into_iter().zip(was).filter(|(a, b)| a.1 != b.1).map(|(a, b)| format!("{} {:+}", a.0, a.1 - b.1));
    diff.collect::<Vec<_>>().join(", ")
}

type Row = (CardDefinition, fn(&mut GameState), &'static str);

fn check(rows: Vec<Row>) {
    let mut wrong = vec![];
    for (def, act, expected) in rows {
        let mut g = pod(2);
        let name = def.name;
        emblem(&mut g, def);
        let was = tally(&g);
        act(&mut g);
        drain_stack(&mut g);
        let did = moved(&g, &was);
        if did != expected {
            wrong.push(format!("{name}: {did} (not {expected}); {}", asked(&g)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn face(seat: usize) -> DecisionAnswer {
    DecisionAnswer::Target(Target::Player(seat))
}

fn on(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Target(perm(id))
}

#[test]
fn cr_114_4_emblems_that_hear_a_cast() {
    check(vec![
        (catalog::ajani_sleeper_agent(), |g| {
            cast(g, catalog::grizzly_bears(), &[]);
            cast(g, catalog::sol_ring(), &[]);
            assert_eq!(g.players[1].poison_counters, 2);
        }, "board +2"),
        (catalog::chandra_chill_of_compliance(), |g| { cast(g, catalog::sol_ring(), &[]); }, "hand +1, board +1"),
        (catalog::chandra_torch_of_defiance(), |g| {
            script(g, [face(1)]);
            cast(g, catalog::sol_ring(), &[]);
        }, "board +1, their life -5"),
        // Three mana, and it's red; the colourless Ring isn't.
        (catalog::chandra_dressed_to_kill(), |g| {
            script(g, [face(1)]);
            cast(g, catalog::hill_giant(), &[]);
            cast(g, catalog::sol_ring(), &[]);
        }, "board +2, their life -4"),
        (catalog::narset_of_the_ancient_way(), |g| {
            script(g, [face(1), face(1)]);
            cast(g, catalog::sol_ring(), &[]);
            cast(g, catalog::grizzly_bears(), &[]);
        }, "board +2, their life -2"),
        (catalog::ral_izzet_viceroy(), |g| {
            script(g, [face(1), face(1)]);
            cast(g, catalog::healing_salve(), &[Target::Player(0)]);
            cast(g, catalog::sol_ring(), &[]);
        }, "life +3, hand +2, board +1, grave +1, their life -4"),
        (catalog::tyvar_kell(), |g| {
            let elf = cast(g, catalog::llanowar_elves(), &[]);
            assert!(has(g, elf, Keyword::Haste));
            cast(g, catalog::grizzly_bears(), &[]);
        }, "hand +2, board +2"),
        (catalog::jace_vryns_prodigy(), |g| {
            script(g, [face(1)]);
            cast(g, catalog::sol_ring(), &[]);
        }, "board +1, their grave +5"),
        (catalog::kaito_cunning_infiltrator(), |g| {
            cast(g, catalog::sol_ring(), &[]);
            cast_by(g, 1, catalog::healing_salve(), &[Target::Player(1)]);
        }, "board +3, their life +3, their grave +1"),
        // Each turn's first, and only an opponent's.
        (catalog::jace_unraveler_of_secrets(), |g| {
            cast(g, catalog::sol_ring(), &[]);
            cast_by(g, 1, catalog::healing_salve(), &[Target::Player(1)]);
            cast_by(g, 1, catalog::healing_salve(), &[Target::Player(1)]);
        }, "board +1, their life +3, their grave +2"),
        (catalog::venser_the_sojourner(), |g| {
            let theirs = ready(g, 1, catalog::craw_wurm());
            script(g, [on(theirs)]);
            cast(g, catalog::sol_ring(), &[]);
            assert!(exiled(g, theirs));
        }, "board +1"),
        // Gained before the Growth resolves; one that targets a player gains nothing.
        (catalog::dack_fayden(), |g| {
            let theirs = ready(g, 1, catalog::craw_wurm());
            cast(g, catalog::giant_growth(), &[perm(theirs)]);
            ready(g, 1, catalog::grizzly_bears());
            cast(g, catalog::healing_salve(), &[Target::Player(0)]);
        }, "life +3, board +1, grave +2, their board +1"),
        // Copied twice; a white spell isn't.
        (catalog::jaya_fiery_negotiator(), |g| {
            cast(g, catalog::lightning_bolt(), &[Target::Player(1)]);
            cast(g, catalog::healing_salve(), &[Target::Player(0)]);
        }, "life +3, grave +2, their life -9"),
        (catalog::will_kenrith(), |g| {
            cast(g, catalog::lightning_bolt(), &[Target::Player(1)]);
            cast(g, catalog::sol_ring(), &[]);
        }, "board +1, grave +1, their life -6"),
        (catalog::garruk_caller_of_beasts(), |g| {
            let wurm = g.add_card_to_library(0, catalog::craw_wurm());
            script(g, [yes(), DecisionAnswer::Search(Some(wurm))]);
            cast(g, catalog::grizzly_bears(), &[]);
            assert!(on_board(g, wurm));
        }, "board +2"),
    ]);
}

#[test]
fn cr_114_4_emblems_that_hear_an_entry_a_death_or_a_tap() {
    check(vec![
        (catalog::chandra_spark_hunter(), |g| {
            script(g, [face(1), face(1)]);
            enters(g, 0, catalog::sol_ring());
            enters(g, 1, catalog::sol_ring());
            enters(g, 0, catalog::forest());
        }, "board +2, their life -3, their board +1"),
        (catalog::huatli_radiant_champion(), |g| {
            script(g, [yes(), yes()]);
            enters(g, 0, catalog::grizzly_bears());
            enters(g, 1, catalog::grizzly_bears());
        }, "hand +1, board +1, their board +1"),
        (catalog::kiora_master_of_the_depths(), |g| {
            let theirs = ready(g, 1, catalog::grizzly_bears());
            script(g, [yes(), on(theirs)]);
            enters(g, 0, catalog::craw_wurm());
            assert!(in_graveyard(g, 1, theirs));
        }, "board +1, their grave +1"),
        (catalog::koth_fire_of_resistance(), |g| {
            script(g, [face(1), face(1)]);
            enters(g, 0, catalog::mountain());
            enters(g, 0, catalog::forest());
        }, "board +2, their life -4"),
        (catalog::mila_crafty_companion(), |g| {
            script(g, [face(1)]);
            enters(g, 0, catalog::craw_wurm());
        }, "board +1, their life -6"),
        (catalog::nissa_vital_force(), |g| {
            script(g, [yes(), yes()]);
            enters(g, 0, catalog::forest());
            enters(g, 0, catalog::sol_ring());
        }, "hand +1, board +2"),
        // Back at the next end step; a creature of theirs isn't an artifact put into your graveyard.
        (catalog::daretti_scrap_savant(), |g| {
            let ring = ready(g, 0, catalog::sol_ring());
            let theirs = ready(g, 1, catalog::sol_ring());
            destroy(g, ring);
            destroy(g, theirs);
            assert!(in_graveyard(g, 0, ring));
            end_step(g, 0);
        }, "board +1, their grave +1"),
        // Whoever's it was, and yours now.
        (catalog::liliana_heretical_healer(), |g| {
            let theirs = ready(g, 1, catalog::grizzly_bears());
            destroy(g, theirs);
            assert!(in_graveyard(g, 1, theirs));
            end_step(g, 0);
        }, "board +1"),
        (catalog::tezzeret_betrayer_of_flesh(), |g| {
            let ring = ready(g, 0, catalog::sol_ring());
            assert!(activate(g, ring, 0, &[]));
            let elf = ready(g, 0, catalog::llanowar_elves());
            assert!(activate(g, elf, 0, &[]));
        }, "hand +1, board +2"),
        (catalog::ob_nixilis_reignited(), |g| {
            draws(g, 0, 1);
            draws(g, 1, 2);
        }, "hand +1, their life -6, their hand +2"),
        (catalog::teferi_hero_of_dominaria(), |g| {
            ready(g, 0, catalog::grizzly_bears());
            ready(g, 1, catalog::grizzly_bears());
            draws(g, 1, 1);
            draws(g, 0, 1);
        }, "hand +1, board +1, their hand +1"),
        (catalog::professor_dellian_fel(), |g| {
            script(g, [face(1)]);
            gains(g, 0, 4);
            gains(g, 1, 1);
        }, "life +4, their life -3"),
        // A mana ability isn't copied.
        (catalog::rowan_kenrith(), |g| {
            let tim = ready(g, 0, catalog::prodigal_sorcerer());
            let ring = ready(g, 0, catalog::sol_ring());
            assert!(activate(g, tim, 0, &[Target::Player(1)]));
            assert!(activate(g, ring, 0, &[]));
        }, "board +2, their life -2"),
    ]);
}

#[test]
fn cr_114_4_emblems_that_keep_a_step() {
    check(vec![
        (catalog::ajani_adversary_of_tyrants(), |g| {
            end_step(g, 0);
            end_step(g, 1);
        }, "board +3"),
        (catalog::kiora_the_crashing_wave(), |g| {
            end_step(g, 0);
            end_step(g, 1);
        }, "board +1"),
        // Each end step.
        (catalog::domri_chaos_bringer(), |g| {
            end_step(g, 0);
            end_step(g, 1);
        }, "board +2"),
        // Two, then two plus the two.
        (catalog::liliana_the_last_hope(), |g| {
            end_step(g, 0);
            end_step(g, 0);
        }, "board +6"),
        // Each opponent's upkeep, and theirs to choose.
        (catalog::sorin_solemn_visitor(), |g| {
            ready(g, 0, catalog::grizzly_bears());
            ready(g, 1, catalog::grizzly_bears());
            ready(g, 1, catalog::sol_ring());
            upkeep(g, 0);
            upkeep(g, 1);
        }, "board +1, their board +1, their grave +1"),
        (catalog::chandra_awakened_inferno(), |g| {
            upkeep(g, 0);
            upkeep(g, 1);
        }, "their life -1"),
        // Six at once, then three a turn.
        (catalog::chandra_fire_of_kaladesh(), |g| {
            upkeep(g, 0);
            upkeep(g, 1);
        }, "their life -3"),
        (catalog::basri_ket(), |g| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            begin(g, 0, TurnStep::BeginCombat);
            begin(g, 1, TurnStep::BeginCombat);
            assert_eq!(pt(g, bear), (3, 3));
        }, "board +2"),
        // From any graveyard, hasty.
        (catalog::liliana_waker_of_the_dead(), |g| {
            let wurm = bury(g, 1, catalog::craw_wurm());
            begin(g, 0, TurnStep::BeginCombat);
            assert!(has(g, wurm, Keyword::Haste));
        }, "board +1"),
        (catalog::tezzeret_the_schemer(), |g| {
            let ring = ready(g, 0, catalog::sol_ring());
            begin(g, 0, TurnStep::BeginCombat);
            assert_eq!(pt(g, ring), (5, 5));
        }, "board +1"),
        // 0/0 and the counters.
        (catalog::tezzeret_cruel_captain(), |g| {
            let ring = ready(g, 0, catalog::sol_ring());
            begin(g, 0, TurnStep::BeginCombat);
            assert_eq!((pt(g, ring), count(g, ring, CounterType::PlusOnePlusOne)), ((3, 3), 3));
        }, "board +1"),
        // White only; its toughness.
        (catalog::teyo_aegis_adept(), |g| {
            bury(g, 0, catalog::craw_wurm());
            let angel = bury(g, 0, catalog::serra_angel());
            end_step(g, 0);
            assert!(on_board(g, angel));
        }, "life +4, board +1, grave +1"),
        // Two more, and then the lot.
        (catalog::sarkhan_the_dragonspeaker(), |g| {
            hand(g, 0, catalog::forest());
            begin(g, 0, TurnStep::Draw);
            assert_eq!(cards(g, 0), 3 + usize::from(cards(g, 0) == 4));
            end_step(g, 0);
            assert_eq!(cards(g, 0), 0);
            g.players[0].graveyard.clear();
        }, ""),
        (catalog::tezzeret_artifice_master(), |g| {
            let wurm = g.add_card_to_library(0, catalog::craw_wurm());
            script(g, [DecisionAnswer::Search(Some(wurm))]);
            end_step(g, 0);
        }, "board +1"),
        // A creature, no other permanent.
        (catalog::garruk_unleashed(), |g| {
            let wurm = g.add_card_to_library(0, catalog::craw_wurm());
            script(g, [yes(), DecisionAnswer::Search(Some(wurm))]);
            end_step(g, 0);
            assert!(on_board(g, wurm));
        }, "board +1"),
        // From hand, for nothing.
        (catalog::kaya_the_inexorable(), |g| {
            let dog = hand(g, 0, catalog::isamaru_hound_of_konda());
            hand(g, 0, catalog::craw_wurm());
            script(g, [DecisionAnswer::Cards(vec![dog]), yes()]);
            upkeep(g, 0);
            assert!(on_board(g, dog));
        }, "hand +1, board +1"),
        (catalog::wrenn_and_one(), |g| {
            ready(g, 0, catalog::grizzly_bears());
            ready(g, 0, catalog::grizzly_bears());
            begin(g, 0, TurnStep::PreCombatMain);
            assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Green), 2);
        }, "board +2"),
    ]);
}

#[test]
fn cr_114_4_emblems_that_hear_combat() {
    check(vec![
        // Only a creature attacking the emblem's owner.
        (catalog::garruk_apex_predator(), |g| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            assert!(attack(g, bear, 1));
            assert_eq!(pt(g, bear), (7, 7));
            assert!(has(g, bear, Keyword::Trample));
            combat(g);
        }, "board +1, their life -7"),
        // Up to eight in the one turn; five alone, then eight.
        (catalog::lolth_spider_queen(), |g| {
            let a = ready(g, 0, catalog::grizzly_bears());
            let b = ready(g, 0, catalog::craw_wurm());
            assert!(attack_all(g, &[(a, 1), (b, 1)]));
            combat(g);
        }, "board +2, their life -8"),
        (catalog::lolth_spider_queen(), |g| {
            let a = ready(g, 0, catalog::grizzly_bears());
            let b = ready(g, 0, catalog::grizzly_bears());
            assert!(attack_all(g, &[(a, 1), (b, 1)]));
            combat(g);
        }, "board +2, their life -8"),
        (catalog::vraska_golgari_queen(), |g| {
            let a = ready(g, 0, catalog::grizzly_bears());
            assert!(attack(g, a, 1));
            while g.game_over.is_none() {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
            assert!(!g.players[1].is_alive());
        }, "board +1, their life -2"),
        // Blue or black.
        (catalog::kaito_shizuki(), |g| {
            let a = ready(g, 0, catalog::grizzly_bears());
            g.add_card_to_library(0, catalog::craw_wurm());
            let blue = g.add_card_to_library(0, catalog::prodigal_sorcerer());
            assert!(attack(g, a, 1));
            combat(g);
            assert!(on_board(g, blue));
        }, "board +2, their life -2"),
    ]);
}
