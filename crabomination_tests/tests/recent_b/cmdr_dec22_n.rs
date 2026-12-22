//! `decks::cmdr_dec22_n` — Commander commons and uncommons.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

fn p1p1(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

fn in_hand(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].hand.iter().any(|c| c.id == id)
}

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).count()
}

fn bury(g: &mut GameState, seat: usize, def: fn() -> CardDefinition, n: usize) -> Vec<CardId> {
    (0..n).map(|_| g.add_card_to_graveyard(seat, def())).collect()
}

fn at(g: &mut GameState, step: TurnStep) {
    g.step = step;
    g.fire_step_triggers(step);
    drain_stack(g);
}

fn block(g: &mut GameState, blocker: CardId, attacker: CardId) {
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).expect("block");
    drain_stack(g);
}

fn equip(g: &mut GameState, equipment: CardId, target: CardId) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Equip { equipment, target }).expect("equip");
    drain_stack(g);
}

fn island_life(g: &GameState) -> Vec<i32> {
    g.players.iter().map(|p| p.life).collect()
}

/// CR 702.95: a soulbonded pair shares the printed keyword.
#[test]
fn soulbond_shares() {
    for (def, k) in [
        (catalog::elgaud_shieldmate as fn() -> _, Keyword::Hexproof),
        (catalog::pathbreaker_wurm, Keyword::Trample),
    ] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        let mate = enters(&mut g, def());
        assert!(has(&g, mate, k.clone()) && has(&g, bear, k));
    }
}

/// Chained Brute wakes only for a sacrifice.
#[test]
fn chained_brute_needs_feeding() {
    let mut g = pod(2);
    let brute = ready(&mut g, 0, catalog::chained_brute());
    g.battlefield_find_mut(brute).unwrap().tapped = true;
    assert!(!activate(&mut g, brute, 0, &[]), "nothing else to sacrifice");
    ready(&mut g, 0, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(!activate(&mut g, brute, 0, &[]), "not your turn");
    g.active_player_idx = 0;
    assert!(activate(&mut g, brute, 0, &[]));
    assert!(!g.battlefield_find(brute).unwrap().tapped);
}

/// Animate Wall lets a Wall attack; Wall of One Thousand Cuts pays for it.
#[test]
fn walls_attack() {
    let mut g = pod(2);
    let wall = ready(&mut g, 0, catalog::wall_of_one_thousand_cuts());
    assert!(activate(&mut g, wall, 0, &[]));
    attack(&mut g, wall, 1);
    let mut g = pod(2);
    let wall = ready(&mut g, 0, catalog::wall_of_one_thousand_cuts());
    cast(&mut g, catalog::animate_wall(), &[perm(wall)]);
    attack(&mut g, wall, 1);
}

/// Eaten by Spiders takes the Equipment, not the Auras.
#[test]
fn eaten_by_spiders_takes_the_gear() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let lance = ready(&mut g, 0, catalog::jousting_lance());
    equip(&mut g, lance, angel);
    assert_eq!(pt(&g, angel), (6, 4));
    assert!(has(&g, angel, Keyword::FirstStrike));
    g.active_player_idx = 1;
    assert!(!has(&g, angel, Keyword::FirstStrike), "only on your turn");
    cast(&mut g, catalog::eaten_by_spiders(), &[perm(angel)]);
    assert!(in_graveyard(&g, 0, angel) && in_graveyard(&g, 0, lance));
}

/// CR 702.43: Domain scales the sweep and the discount.
#[test]
fn domain_counts_basic_types() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    ready(&mut g, 0, catalog::island());
    ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::drag_to_the_bottom(), &[]);
    assert_eq!(pt(&g, wurm), (3, 1));

    let brand = ready(&mut g, 0, catalog::radhas_firebrand());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 4);
    g.priority.player_with_priority = 0;
    let pump = |g: &mut GameState| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: brand,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
    };
    pump(&mut g).expect("{5}{R} less {2}");
    drain_stack(&mut g);
    assert_eq!(pt(&g, brand), (5, 3));
    assert!(!activate(&mut g, brand, 0, &[]), "once a turn");
}

/// Radha's Firebrand cows only a weaker creature of the defender's.
#[test]
fn radhas_firebrand_cows_the_weak() {
    let mut g = pod(3);
    let brand = ready(&mut g, 0, catalog::radhas_firebrand());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let bystander = ready(&mut g, 2, catalog::grizzly_bears());
    attack(&mut g, brand, 1);
    assert!(has(&g, bear, Keyword::CantBlock));
    assert!(!has(&g, giant, Keyword::CantBlock) && !has(&g, bystander, Keyword::CantBlock));
}

/// End-step and enters value.
#[test]
fn small_value_triggers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::insectoid_exterminator());
    let top = g.players[0].library[0].id;
    script(&mut g, vec![DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![top] }]);
    at(&mut g, TurnStep::End);
    assert_eq!(g.players[0].library[0].id, top, "nothing left");
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    at(&mut g, TurnStep::End);
    assert_eq!(g.players[0].library.last().unwrap().id, top);

    let mut g = pod(2);
    let life = g.players[0].life;
    ready(&mut g, 0, catalog::tel_jilad_fallen());
    enters(&mut g, catalog::shepherd_of_heroes());
    assert_eq!(g.players[0].life, life + 4, "a Warrior and a Cleric");
    let held = g.players[0].hand.len();
    let knot = enters(&mut g, catalog::metalspinners_puzzleknot());
    assert!(activate(&mut g, knot, 0, &[]));
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (held + 2, life + 2));
}

/// CR 107.3: Molder's X is both the mana value and the life.
#[test]
fn molder_matches_x() {
    let mut g = pod(2);
    let lance = ready(&mut g, 1, catalog::jousting_lance());
    let life = g.players[0].life;
    for (x, ok) in [(3, false), (2, true)] {
        let id = g.add_card_to_hand(0, catalog::molder());
        flood(&mut g, 0);
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(perm(lance)),
            additional_targets: vec![],
            mode: None,
            x_value: Some(x),
        });
        assert_eq!(cast.is_ok(), ok, "X = {x}");
        drain_stack(&mut g);
    }
    assert!(in_graveyard(&g, 1, lance));
    assert_eq!(g.players[0].life, life + 2);
}

/// Hellion Eruption trades the team one for one.
#[test]
fn hellion_eruption_trades_the_team() {
    let mut g = pod(3);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::hellion_eruption(), &[]);
    assert_eq!(tokens(&g, 0), 3);
    assert!(g.battlefield_find(theirs).is_some());
}

/// CR 712: the transformers, and Blightsower's two saproling triggers.
#[test]
fn transformers_flip() {
    let mut g = pod(2);
    let gargoyle = ready(&mut g, 0, catalog::thraben_gargoyle());
    assert!(activate(&mut g, gargoyle, 0, &[]));
    assert_eq!(pt(&g, gargoyle), (4, 2));
    assert!(has(&g, gargoyle, Keyword::Flying) && !has(&g, gargoyle, Keyword::Defender));
    let thallid = ready(&mut g, 0, catalog::blightreaper_thallid());
    assert!(activate(&mut g, thallid, 0, &[]));
    assert_eq!((pt(&g, thallid), tokens(&g, 0)), ((3, 3), 1));
    destroy(&mut g, thallid);
    assert_eq!(tokens(&g, 0), 2);
}

/// CR 702.142: Boast wants an attack first.
#[test]
fn boasts_need_an_attack() {
    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::grizzly_bears, 1)[0];
    let draugr = ready(&mut g, 0, catalog::draugr_recruiter());
    assert!(!activate(&mut g, draugr, 0, &[perm(dead)]));
    attack(&mut g, draugr, 1);
    assert!(activate(&mut g, draugr, 0, &[perm(dead)]));
    assert!(in_hand(&g, 0, dead));

    let mut g = pod(2);
    let seeker = ready(&mut g, 0, catalog::horizon_seeker());
    attack(&mut g, seeker, 1);
    let land = g.players[0].library[3].id;
    script(&mut g, vec![DecisionAnswer::Search(Some(land))]);
    assert!(activate(&mut g, seeker, 0, &[]));
    assert!(in_hand(&g, 0, land));
}

/// Riders keyed on the destroyed card's mana value.
#[test]
fn removal_reads_mana_value() {
    for (def, gained) in [(catalog::grizzly_bears as fn() -> _, 3), (catalog::craw_wurm, 0)] {
        let mut g = pod(2);
        let victim = ready(&mut g, 1, def());
        let life = g.players[0].life;
        cast(&mut g, catalog::extinguish_the_light(), &[perm(victim)]);
        assert!(in_graveyard(&g, 1, victim));
        assert_eq!(g.players[0].life, life + gained);
    }
    for (def, drawn) in [(catalog::sol_ring as fn() -> _, 1), (catalog::jousting_lance, 0)] {
        let mut g = pod(2);
        let victim = ready(&mut g, 1, def());
        cast(&mut g, catalog::raze_to_the_ground(), &[perm(victim)]);
        assert!(in_graveyard(&g, 1, victim));
        assert_eq!(g.players[0].hand.len(), drawn);
    }
}

/// Thrull Retainer dies so its host doesn't.
#[test]
fn thrull_retainer_regenerates() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let thrull = cast(&mut g, catalog::thrull_retainer(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(activate(&mut g, thrull, 0, &[]));
    destroy(&mut g, bear);
    assert!(g.battlefield_find(bear).is_some_and(|c| c.tapped));
}

/// Hellion Crucible charges twice, then erupts.
#[test]
fn hellion_crucible_erupts() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::hellion_crucible());
    assert!(!activate(&mut g, land, 2, &[]));
    for _ in 0..2 {
        assert!(activate(&mut g, land, 1, &[]));
        g.battlefield_find_mut(land).unwrap().tapped = false;
    }
    assert!(activate(&mut g, land, 2, &[]));
    assert!(in_graveyard(&g, 0, land));
    let hellion = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert!(has(&g, hellion, Keyword::Haste));
}

/// Junkyard Genius eats its Powerstone for the others, not itself.
#[test]
fn junkyard_genius_rallies_the_others() {
    let mut g = pod(2);
    let genius = enters(&mut g, catalog::junkyard_genius());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let stone = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    script(&mut g, vec![DecisionAnswer::Cards(vec![stone])]);
    assert!(activate(&mut g, genius, 0, &[]));
    assert_eq!((pt(&g, bear), pt(&g, genius)), ((3, 2), (2, 2)));
    assert!(has(&g, bear, Keyword::Menace) && has(&g, bear, Keyword::Haste) && !has(&g, genius, Keyword::Haste));
}

/// Volition Reins steals and untaps.
#[test]
fn volition_reins_takes_the_wheel() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    cast(&mut g, catalog::volition_reins(), &[perm(ring)]);
    let ring = g.battlefield_find(ring).unwrap();
    assert!(ring.controller == 0 && !ring.tapped);
}

/// Arm the Cathars: +3, +2, +1 down the line, and one target is enough.
#[test]
fn arm_the_cathars_ranks_them() {
    for n in [1usize, 3] {
        let mut g = pod(2);
        let ids: Vec<_> = (0..n).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
        let targets: Vec<_> = ids.iter().map(|&c| perm(c)).collect();
        cast(&mut g, catalog::arm_the_cathars(), &targets);
        for (i, &c) in ids.iter().enumerate() {
            assert_eq!(pt(&g, c).0, 5 - i as i32);
            assert!(has(&g, c, Keyword::Vigilance));
        }
    }
}

/// Ooze Garden's Ooze is as big as what it ate; Oozes are off the menu.
#[test]
fn ooze_garden_grows() {
    let mut g = pod(2);
    let garden = ready(&mut g, 0, catalog::ooze_garden());
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, garden, 0, &[]));
    let ooze = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(pt(&g, ooze), (6, 6));
    assert!(!activate(&mut g, garden, 0, &[]));
}

/// Expendable Lackey swims on from the graveyard.
#[test]
fn expendable_lackey_becomes_a_fish() {
    let mut g = pod(2);
    let lackey = bury(&mut g, 0, catalog::expendable_lackey, 1)[0];
    assert!(activate(&mut g, lackey, 0, &[]));
    assert!(g.exile.iter().any(|c| c.id == lackey));
    let fish = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert!(has(&g, fish, Keyword::Unblockable));
}

/// Sheoldred's Restoration charges the mana value, or pays it kicked.
#[test]
fn sheoldreds_restoration_has_a_price() {
    for kicked in [false, true] {
        let mut g = pod(2);
        let wurm = bury(&mut g, 0, catalog::craw_wurm, 1)[0];
        let life = g.players[0].life;
        let id = g.add_card_to_hand(0, catalog::sheoldreds_restoration());
        flood(&mut g, 0);
        let (target, additional_targets) = (Some(perm(wurm)), vec![]);
        let action = if kicked {
            GameAction::CastSpellKicked { card_id: id, target, additional_targets, mode: None, x_value: None }
        } else {
            GameAction::CastSpell { card_id: id, target, additional_targets, mode: None, x_value: None }
        };
        g.perform_action(action).unwrap();
        drain_stack(&mut g);
        assert!(g.battlefield_find(wurm).is_some() && g.exile.iter().any(|c| c.id == id));
        assert_eq!(g.players[0].life, if kicked { life + 6 } else { life - 6 });
    }
}

/// Enters-with counters read their conditions.
#[test]
fn entry_counters_read_the_game() {
    let mut g = pod(2);
    let hurler = enters(&mut g, catalog::hovel_hurler());
    assert_eq!(pt(&g, hurler), (4, 5));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, hurler, 0, &[perm(hurler)]), "another creature");
    assert!(activate(&mut g, hurler, 0, &[perm(bear)]));
    assert_eq!((pt(&g, hurler), pt(&g, bear)), ((5, 6), (3, 2)));
    assert!(has(&g, bear, Keyword::Flying));

    bury(&mut g, 0, catalog::grizzly_bears, 3);
    let raiders = enters(&mut g, catalog::golgari_raiders());
    assert_eq!(pt(&g, raiders), (3, 3));

    let small = enters(&mut g, catalog::gravetiller_wurm());
    assert_eq!(pt(&g, small), (4, 4));
    destroy(&mut g, bear);
    let big = enters(&mut g, catalog::gravetiller_wurm());
    assert_eq!(pt(&g, big), (8, 8));
}

/// CR 106.10: Steel Exemplar counts the colors spent, not the colors held.
#[test]
fn steel_exemplar_counts_colors_spent() {
    for (colors, size) in [(&[Color::Red][..], 6), (&[Color::Red, Color::Blue][..], 4)] {
        let mut g = pod(2);
        for &c in colors {
            g.players[0].mana_pool.add(c, 5 / colors.len() as u32 + 1);
        }
        if colors.len() == 1 {
            g.players[0].mana_pool.empty();
            g.players[0].mana_pool.add(Color::Red, 5);
        } else {
            g.players[0].mana_pool.empty();
            g.players[0].mana_pool.add(Color::Red, 3);
            g.players[0].mana_pool.add(Color::Blue, 2);
        }
        let id = g.add_card_to_hand(0, catalog::steel_exemplar());
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(pt(&g, id), (size, size));
    }
}

/// CR 603.4: Stampeding Elk Herd needs eight power.
#[test]
fn stampeding_elk_herd_is_formidable() {
    for helped in [false, true] {
        let mut g = pod(2);
        let elk = ready(&mut g, 0, catalog::stampeding_elk_herd());
        if helped {
            ready(&mut g, 0, catalog::hill_giant());
        }
        attack(&mut g, elk, 1);
        assert_eq!(has(&g, elk, Keyword::Trample), helped);
    }
}

/// Goblin Barrage kicked with a Goblin hits a face as well.
#[test]
fn goblin_barrage_kicks() {
    let mut g = pod(3);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 0, catalog::mons_goblin_raiders());
    let id = g.add_card_to_hand(0, catalog::goblin_barrage());
    flood(&mut g, 0);
    let life = g.players[2].life;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id,
        target: Some(perm(giant)),
        additional_targets: vec![Target::Player(2)],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, giant));
    assert_eq!(g.players[2].life, life - 4);
}

/// Digs that take the right card.
#[test]
fn digs_take_their_kind() {
    let mut g = pod(2);
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.players[0].library.rotate_right(1);
    script(&mut g, vec![DecisionAnswer::Cards(vec![bear])]);
    cast(&mut g, catalog::warm_welcome(), &[]);
    assert!(in_hand(&g, 0, bear));
    assert_eq!(tokens(&g, 0), 1);
    let gargoyle = g.add_card_to_library(0, catalog::thraben_gargoyle());
    g.players[0].library.rotate_right(1);
    script(&mut g, vec![DecisionAnswer::Cards(vec![gargoyle])]);
    enters(&mut g, catalog::overgrown_pest());
    assert!(in_hand(&g, 0, gargoyle), "a double-faced card counts");
}

/// Cast triggers: Skywise Teachings pays, Inspired Sprite studies.
#[test]
fn cast_triggers_fire() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::skywise_teachings());
    let sprite = ready(&mut g, 0, catalog::inspired_sprite());
    g.battlefield_find_mut(sprite).unwrap().tapped = true;
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::allied_assault(), &[perm(sprite)]);
    assert_eq!(tokens(&g, 0), 1);
    assert!(g.battlefield_find(sprite).unwrap().tapped, "not a Wizard spell");
    assert_eq!(pt(&g, sprite), (3, 3), "a one-Wizard party");
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    enters(&mut g, catalog::watertrap_weaver());
    assert!(!g.battlefield_find(sprite).unwrap().tapped);
}

/// Possessed Skaab returns a card and is exiled in its turn.
#[test]
fn possessed_skaab_is_exiled() {
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::lightning_bolt, 1)[0];
    let skaab = enters(&mut g, catalog::possessed_skaab());
    assert!(in_hand(&g, 0, bolt));
    destroy(&mut g, skaab);
    assert!(g.exile.iter().any(|c| c.id == skaab));
}

/// Spined Tyrranax trains something for {2}{G}.
#[test]
fn spined_tyrranax_trains() {
    let mut g = pod(2);
    let tyrranax = ready(&mut g, 0, catalog::spined_tyrranax());
    flood(&mut g, 0);
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Target(perm(tyrranax))]);
    at(&mut g, TurnStep::BeginCombat);
    assert_eq!(pt(&g, tyrranax), (6, 6));
    assert!(has(&g, tyrranax, Keyword::Trample));
}

/// Thorn Lieutenant answers opponents' targeting only.
#[test]
fn thorn_lieutenant_calls_kin() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::thorn_lieutenant());
    cast(&mut g, catalog::giant_growth(), &[perm(mine)]);
    assert_eq!(tokens(&g, 0), 0);
    let theirs = ready(&mut g, 1, catalog::thorn_lieutenant());
    cast(&mut g, catalog::giant_growth(), &[perm(theirs)]);
    assert_eq!(tokens(&g, 1), 1);
}

/// Mightstone's Animation wakes an artifact and draws.
#[test]
fn mightstones_animation_wakes_a_ring() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::mightstones_animation(), &[perm(ring)]);
    assert_eq!(pt(&g, ring), (4, 4));
    assert_eq!(g.players[0].hand.len(), 1);
}

/// CR 502.3: tapped down, by Aura or for one untap.
#[test]
fn tap_downs_hold() {
    let mut g = pod(2);
    let knotted = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::waterknot(), &[perm(knotted)]);
    let trapped = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, vec![DecisionAnswer::Target(perm(trapped))]);
    enters(&mut g, catalog::watertrap_weaver());
    let tapped = |g: &GameState, c| g.battlefield_find(c).unwrap().tapped;
    assert!(tapped(&g, knotted) && tapped(&g, trapped));
    g.active_player_idx = 1;
    g.do_untap();
    assert!(tapped(&g, knotted) && tapped(&g, trapped));
    g.do_untap();
    assert!(tapped(&g, knotted) && !tapped(&g, trapped));
}

/// Trial of Knowledge comes home for a Cartouche.
#[test]
fn trial_of_knowledge_returns() {
    let mut g = pod(2);
    let trial = cast(&mut g, catalog::trial_of_knowledge(), &[]);
    assert_eq!(g.players[0].hand.len(), 2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::cartouche_of_strength(), &[perm(bear)]);
    assert!(in_hand(&g, 0, trial));
}

/// Celestial Regulator holds the tap only with a counter around.
#[test]
fn celestial_regulator_regulates() {
    for countered in [false, true] {
        let mut g = pod(2);
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if countered {
            g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        }
        enters(&mut g, catalog::celestial_regulator());
        g.active_player_idx = 1;
        g.do_untap();
        assert_eq!(g.battlefield_find(giant).unwrap().tapped, countered);
    }
}

/// Combat damage triggers name the right player at a table of three.
#[test]
fn shockmaw_dragon_scorches_the_hit_player() {
    let mut g = pod(3);
    let dragon = ready(&mut g, 0, catalog::shockmaw_dragon());
    let elves: Vec<_> = (0..3).map(|s| ready(&mut g, s, catalog::llanowar_elves())).collect();
    attack(&mut g, dragon, 2);
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 2, elves[2]));
    assert!(g.battlefield_find(elves[0]).is_some() && g.battlefield_find(elves[1]).is_some());
}

/// CR 509: block triggers on both sides of combat.
#[test]
fn block_triggers_fire() {
    let mut g = pod(2);
    let toad = ready(&mut g, 0, catalog::chub_toad());
    let elves = ready(&mut g, 1, catalog::llanowar_elves());
    attack(&mut g, toad, 1);
    block(&mut g, elves, toad);
    assert_eq!(pt(&g, toad), (3, 3));

    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let goblin = ready(&mut g, 1, catalog::ornery_goblin());
    attack(&mut g, giant, 1);
    block(&mut g, goblin, giant);
    assert_eq!(g.battlefield_find(giant).unwrap().damage, 1);

    let mut g = pod(2);
    let snake = ready(&mut g, 0, catalog::spellweaver_eternal());
    let beast = ready(&mut g, 1, catalog::meglonoth());
    let life = island_life(&g);
    attack(&mut g, snake, 1);
    block(&mut g, beast, snake);
    assert_eq!(island_life(&g), vec![life[0] - 6, life[1] - 2]);
}

/// Witch's Vengeance hits one type; Taunting Challenge lures.
#[test]
fn witchs_vengeance_and_taunting_challenge() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::CreatureType(crabomination::card::CreatureType::Giant)]);
    cast(&mut g, catalog::witchs_vengeance(), &[]);
    assert!(in_graveyard(&g, 1, giant) && g.battlefield_find(bear).is_some());
    cast(&mut g, catalog::taunting_challenge(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::AllMustBlock));
}

/// Baffling End hands over a Dinosaur when it goes.
#[test]
fn baffling_end_leaves_a_dinosaur() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let end = enters(&mut g, catalog::baffling_end());
    assert!(g.exile.iter().any(|c| c.id == bear));
    script(&mut g, vec![DecisionAnswer::Target(Target::Player(2))]);
    destroy(&mut g, end);
    assert_eq!(tokens(&g, 1) + tokens(&g, 2), 1);
}

/// Vigorspore Wurm's undergrowth pump.
#[test]
fn vigorspore_wurm_pumps() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::grizzly_bears, 2);
    let wurm = enters(&mut g, catalog::vigorspore_wurm());
    assert_eq!(pt(&g, wurm), (8, 6));
    assert!(has(&g, wurm, Keyword::Vigilance) && has(&g, wurm, Keyword::CantBeBlockedByMoreThanOne));
}

/// Lightning Shrieker goes back to its owner's library.
#[test]
fn lightning_shrieker_goes_home() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 1, catalog::lightning_shrieker());
    g.battlefield_find_mut(dragon).unwrap().controller = 0;
    at(&mut g, TurnStep::End);
    assert!(g.players[1].library.iter().any(|c| c.id == dragon));
}

/// Sacrifice payoffs: exploit and the Bloodsucker.
#[test]
fn sacrifice_payoffs_pay() {
    let mut g = pod(4);
    let sucker = ready(&mut g, 0, catalog::kheru_bloodsucker());
    ready(&mut g, 0, catalog::craw_wurm());
    let life = island_life(&g);
    assert!(activate(&mut g, sucker, 0, &[]));
    assert_eq!(p1p1(&g, sucker), 1);
    assert_eq!(island_life(&g), vec![life[0] + 2, life[1] - 2, life[2] - 2, life[3] - 2]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![bear])]);
    enters(&mut g, catalog::vulturous_aven());
    assert!(in_graveyard(&g, 0, bear));
    assert_eq!(g.players[0].hand.len(), 2);
}

/// Aura triggers read the enchanted creature's side.
#[test]
fn aura_triggers_read_the_host() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::luminous_wake(), &[perm(bear)]);
    let life = island_life(&g);
    attack(&mut g, bear, 1);
    assert_eq!(island_life(&g), vec![life[0] + 4, life[1]]);

    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::spiteful_shadows(), &[perm(giant)]);
    cast(&mut g, catalog::banewasp_affliction(), &[perm(giant)]);
    let life = island_life(&g);
    cast(&mut g, catalog::lightning_bolt(), &[perm(giant)]);
    assert!(in_graveyard(&g, 1, giant));
    assert_eq!(island_life(&g), vec![life[0], life[1] - 6], "three and three");
}

/// Jarl of the Forsaken finishes the wounded.
#[test]
fn jarl_finishes_the_wounded() {
    let mut g = pod(2);
    let hurt = ready(&mut g, 1, catalog::craw_wurm());
    let fresh = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::lightning_bolt(), &[perm(hurt)]);
    enters(&mut g, catalog::jarl_of_the_forsaken());
    assert!(in_graveyard(&g, 1, hurt) && g.battlefield_find(fresh).is_some());
}

/// Upkeep enchantments: Breeding Pit's rent, Phyrexian Etchings' bill.
#[test]
fn rent_comes_due() {
    let mut g = pod(2);
    let pit = ready(&mut g, 0, catalog::breeding_pit());
    at(&mut g, TurnStep::End);
    assert_eq!(tokens(&g, 0), 1);
    at(&mut g, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 0, pit), "nothing to pay with");

    let etchings = ready(&mut g, 0, catalog::phyrexian_etchings());
    g.battlefield_find_mut(etchings).unwrap().add_counters(CounterType::Age, 2);
    at(&mut g, TurnStep::End);
    assert_eq!(g.players[0].hand.len(), 2);
    let life = g.players[0].life;
    destroy(&mut g, etchings);
    assert_eq!(g.players[0].life, life - 4);
}

/// Iceberg melts for mana.
#[test]
fn iceberg_melts() {
    let mut g = pod(2);
    let id = g.add_card_to_hand(0, catalog::iceberg());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(2),
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(activate(&mut g, id, 0, &[]));
    for left in (0..3).rev() {
        assert!(activate(&mut g, id, 1, &[]));
        assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Ice), left);
    }
    assert!(!activate(&mut g, id, 1, &[]));
}

/// Ghostly Possession: aloft, and out of the fight.
#[test]
fn ghostly_possession_takes_it_out() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::ghostly_possession(), &[perm(wurm)]);
    assert!(has(&g, wurm, Keyword::Flying));
    let life = g.players[1].life;
    attack(&mut g, wurm, 1);
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.players[1].life, life);
}

/// Conditional riders on two instants.
#[test]
fn instants_with_riders() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let id = g.add_card_to_hand(0, catalog::turn_into_a_pumpkin());
    g.players[0].mana_pool.add(Color::Blue, 4);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(perm(ring)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 1, ring));
    assert_eq!((g.players[0].hand.len(), tokens(&g, 0)), (1, 1));

    for modified in [false, true] {
        let mut g = pod(2);
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if modified {
            g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        }
        let life = g.players[1].life;
        cast(&mut g, catalog::kamis_flare(), &[perm(giant)]);
        assert!(in_graveyard(&g, 1, giant));
        assert_eq!(g.players[1].life, life - if modified { 2 } else { 0 });
    }
}

/// Mighty Emergence rewards the big and skips the small.
#[test]
fn mighty_emergence_rewards_size() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mighty_emergence());
    let bear = enters(&mut g, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let wurm = enters(&mut g, catalog::craw_wurm());
    assert_eq!((p1p1(&g, bear), p1p1(&g, wurm)), (0, 2));
}

/// Zulaport Duelist shrinks one and mills its controller.
#[test]
fn zulaport_duelist_ducks() {
    let mut g = pod(3);
    let giant = ready(&mut g, 2, catalog::hill_giant());
    script(&mut g, vec![DecisionAnswer::Target(perm(giant))]);
    enters(&mut g, catalog::zulaport_duelist());
    assert_eq!(pt(&g, giant), (1, 3));
    assert_eq!(g.players[2].graveyard.len(), 2);
}

/// CR 711: Nirkana Cutthroat climbs its two bands.
#[test]
fn nirkana_cutthroat_levels() {
    let mut g = pod(2);
    let vampire = ready(&mut g, 0, catalog::nirkana_cutthroat());
    assert!(activate(&mut g, vampire, 0, &[]));
    assert_eq!(pt(&g, vampire), (4, 3));
    assert!(has(&g, vampire, Keyword::Deathtouch) && !has(&g, vampire, Keyword::FirstStrike));
    assert!(activate(&mut g, vampire, 0, &[]) && activate(&mut g, vampire, 0, &[]));
    assert_eq!(pt(&g, vampire), (5, 4));
    assert!(has(&g, vampire, Keyword::FirstStrike));
}

/// Skull Raid draws what the victim could not discard.
#[test]
fn skull_raid_draws_the_difference() {
    for held in 0..=3 {
        let mut g = pod(2);
        for _ in 0..held {
            g.add_card_to_hand(1, catalog::island());
        }
        cast(&mut g, catalog::skull_raid(), &[Target::Player(1)]);
        assert_eq!(g.players[1].graveyard.len(), held.min(2));
        assert_eq!(g.players[0].hand.len(), 2 - held.min(2), "{held} in hand");
    }
}

/// Retaliator Griffin counts an opponent's damage, not your own.
#[test]
fn retaliator_griffin_keeps_score() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::retaliator_griffin());
    let theirs = ready(&mut g, 1, catalog::retaliator_griffin());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!((p1p1(&g, mine), p1p1(&g, theirs)), (0, 3));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(p1p1(&g, mine), 0);
}

/// Attackers' value: Geoderm's pump, the Tribune's Saprolings.
#[test]
fn attackers_add_value() {
    let mut g = pod(2);
    let geoderm = ready(&mut g, 0, catalog::rampaging_geoderm());
    attack(&mut g, geoderm, 1);
    assert_eq!(pt(&g, geoderm), (4, 4));
    assert_eq!(p1p1(&g, geoderm), 0, "a player is no battle");

    let mut g = pod(2);
    let tribune = ready(&mut g, 0, catalog::tribune_of_rot());
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.players[0].library.rotate_right(1);
    attack(&mut g, tribune, 1);
    assert_eq!(tokens(&g, 0), 1);
}

/// Equipment: Mantle of Tides rides the second draw, the Whip pays X.
#[test]
fn equipment_moves_and_pumps() {
    let mut g = pod(2);
    let mantle = ready(&mut g, 0, catalog::mantle_of_tides());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let whip = ready(&mut g, 0, catalog::demonspine_whip());
    enters(&mut g, catalog::trial_of_knowledge());
    assert_eq!(g.battlefield_find(mantle).unwrap().attached_to, Some(bear));
    assert_eq!(pt(&g, bear), (3, 4));
    equip(&mut g, whip, bear);
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: whip,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: Some(4),
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (7, 4));
    let regimen = cast(&mut g, catalog::daily_regimen(), &[perm(bear)]);
    assert!(activate(&mut g, regimen, 0, &[]));
    assert_eq!(p1p1(&g, bear), 1);
}

/// Liliana's Scorn finds its Liliana in the graveyard.
#[test]
fn lilianas_scorn_finds_liliana() {
    let mut g = pod(2);
    let liliana = bury(&mut g, 0, catalog::liliana_death_mage, 1)[0];
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Search(Some(liliana))]);
    cast(&mut g, catalog::lilianas_scorn(), &[perm(bear)]);
    assert!(in_graveyard(&g, 1, bear) && in_hand(&g, 0, liliana));
}

/// Plain bodies: Acid-Spewer Dragon's unmasking and Frostwalla's snow.
#[test]
fn acid_spewer_dragon_and_frostwalla() {
    let mut g = pod(2);
    let friend = ready(&mut g, 0, catalog::shockmaw_dragon());
    let id = g.add_card_to_hand(0, catalog::acid_spewer_dragon());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: id }).expect("morph");
    drain_stack(&mut g);
    flood(&mut g, 0);
    g.perform_action(GameAction::TurnFaceUp { card_id: id }).expect("unmask");
    drain_stack(&mut g);
    assert_eq!((p1p1(&g, friend), p1p1(&g, id)), (1, 1), "megamorph's own counter");
    let lizard = ready(&mut g, 0, catalog::frostwalla());
    assert!(!activate(&mut g, lizard, 0, &[]), "no snow mana");
    ready(&mut g, 0, catalog::snow_covered_forest());
    assert!(activate(&mut g, lizard, 0, &[]));
    assert_eq!(pt(&g, lizard), (4, 4));
}
