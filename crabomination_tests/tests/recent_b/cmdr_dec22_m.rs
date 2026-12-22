//! `decks::cmdr_dec22_m` — Commander commons and uncommons.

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

/// Enter-the-battlefield removal and value, each read off its board.
#[test]
fn enters_triggers_scale() {
    let mut g = pod(3);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    bury(&mut g, 0, catalog::grizzly_bears, 3);
    enters(&mut g, catalog::ossuary_rats());
    assert!(in_graveyard(&g, 1, giant), "three creature cards, three damage");

    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, catalog::explosive_prodigy());
    assert!(in_graveyard(&g, 1, bear), "red and black among permanents");

    let life = g.players[0].life;
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let net = enters(&mut g, catalog::static_net());
    assert!(g.exile.iter().any(|c| c.id == wurm));
    assert_eq!(g.players[0].life, life + 2);
    assert!(g.battlefield.iter().any(|c| c.is_token && c.tapped));
    destroy(&mut g, net);
    assert!(g.battlefield_find(wurm).is_some());
}

/// CR 603.4: Pit Keeper needs its four creature cards.
#[test]
fn pit_keeper_wants_four() {
    for (n, back) in [(3, false), (4, true)] {
        let mut g = pod(2);
        let dead = bury(&mut g, 0, catalog::grizzly_bears, n);
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        enters(&mut g, catalog::pit_keeper());
        assert_eq!(dead.iter().any(|&c| in_hand(&g, 0, c)), back, "{n} creature cards");
    }
}

/// Old-Growth Dryads: every opponent is offered a basic, you are not.
#[test]
fn old_growth_dryads_ramp_the_table() {
    let mut g = pod(4);
    let basics: Vec<_> = (0..4).map(|s| g.players[s].library[0].id).collect();
    script(
        &mut g,
        (1..4)
            .flat_map(|s| [DecisionAnswer::Bool(true), DecisionAnswer::Search(Some(basics[s]))])
            .collect(),
    );
    enters(&mut g, catalog::old_growth_dryads());
    for (seat, &land) in basics.iter().enumerate() {
        let got = g.battlefield_find(land);
        assert_eq!(got.is_some_and(|c| c.tapped && c.controller == seat), seat != 0, "seat {seat}");
    }
}

/// Isolation at Orthanc buries a creature under one card.
#[test]
fn isolation_at_orthanc_is_second_from_top() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::isolation_at_orthanc(), &[perm(bear)]);
    assert_eq!(g.players[1].library[1].id, bear);
}

/// Reinforcements stacks creature cards from the graveyard.
#[test]
fn reinforcements_restocks() {
    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::grizzly_bears, 3);
    let targets: Vec<_> = dead.iter().map(|&c| perm(c)).collect();
    cast(&mut g, catalog::reinforcements(), &targets);
    let top: Vec<_> = g.players[0].library.iter().take(3).map(|c| c.id).collect();
    assert!(dead.iter().all(|c| top.contains(c)));
}

/// Scourge of Kher Ridges burns the ground, then the other fliers.
#[test]
fn scourge_of_kher_ridges_sweeps() {
    let mut g = pod(3);
    let scourge = ready(&mut g, 0, catalog::scourge_of_kher_ridges());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 2, catalog::serra_angel());
    assert!(activate(&mut g, scourge, 0, &[]));
    assert!(in_graveyard(&g, 1, bear) && g.battlefield_find(angel).is_some());
    assert!(activate(&mut g, scourge, 1, &[]));
    assert!(in_graveyard(&g, 2, angel) && g.battlefield_find(scourge).is_some());
}

/// Dire Mimic stays an artifact while it is a 5/5.
#[test]
fn dire_mimic_stands_up() {
    let mut g = pod(2);
    let mimic = ready(&mut g, 0, catalog::dire_mimic());
    assert!(activate(&mut g, mimic, 1, &[]));
    assert_eq!(pt(&g, mimic), (5, 5));
    assert!(g.computed_permanent(mimic).unwrap().card_types().contains(&crabomination::card::CardType::Artifact));
    assert!(activate(&mut g, mimic, 0, &[]));
    assert!(g.battlefield_find(mimic).is_none());
}

/// The Auras and Equipment do what they print.
#[test]
fn attachments_apply() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    bury(&mut g, 0, catalog::island, 2);
    cast(&mut g, catalog::spontaneous_mutation(), &[perm(giant)]);
    assert_eq!(pt(&g, giant), (1, 3));

    let life = g.players[0].life;
    cast(&mut g, catalog::deserts_hold(), &[perm(giant)]);
    assert_eq!(g.players[0].life, life, "no Desert");
    assert!(has(&g, giant, Keyword::CantActivateAbilities) && has(&g, giant, Keyword::CantBlock));
    let desert = catalog::desert();
    g.add_card_to_graveyard(0, desert);
    cast(&mut g, catalog::deserts_hold(), &[perm(giant)]);
    assert_eq!(g.players[0].life, life + 3);

    let knight = ready(&mut g, 0, catalog::white_knight());
    cast(&mut g, catalog::shining_armor(), &[perm(knight)]);
    assert_eq!(pt(&g, knight), (2, 4));
    assert!(has(&g, knight, Keyword::Vigilance));
}

/// Crystallization shatters when its host is targeted by anything.
#[test]
fn crystallization_exiles_the_targeted() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let other = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::crystallization(), &[perm(wurm)]);
    cast(&mut g, catalog::giant_growth(), &[perm(other)]);
    assert!(g.battlefield_find(wurm).is_some());
    cast(&mut g, catalog::giant_growth(), &[perm(wurm)]);
    assert!(g.exile.iter().any(|c| c.id == wurm));
}

/// Slivers lend: outlast to the others, the feeding trigger to all.
#[test]
fn slivers_share() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::enduring_sliver());
    let vampire = ready(&mut g, 0, catalog::vampiric_sliver());
    assert!(activate(&mut g, vampire, 0, &[]));
    assert_eq!(p1p1(&g, vampire), 1);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ctx = EffectContext::for_ability(vampire, 0, Some(perm(bear)));
    let bite = Effect::DealDamage {
        to: Selector::Target(0),
        amount: crabomination::effect::Value::Const(2),
    };
    let ev = g.resolve_effect(&bite, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(p1p1(&g, vampire), 2);
}

/// Force Away loots only with a 4-power creature.
#[test]
fn force_away_is_ferocious() {
    for big in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        if big {
            ready(&mut g, 0, catalog::craw_wurm());
        }
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        let force = cast(&mut g, catalog::force_away(), &[perm(bear)]);
        assert!(in_hand(&g, 1, bear) && in_graveyard(&g, 0, force));
        assert_eq!(g.players[0].graveyard.len(), 1 + usize::from(big));
    }
}

/// Hostile Takeover: the shrunken die, the enlarged live.
#[test]
fn hostile_takeover_sorts_the_table() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let bystander = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::hostile_takeover(), &[perm(wurm), perm(bear)]);
    assert!(in_graveyard(&g, 1, wurm) && in_graveyard(&g, 2, bystander));
    assert_eq!(pt(&g, bear), (4, 4));
}

/// Attack triggers: energy, Insects, and a paid can't-block.
#[test]
fn attack_triggers_fire() {
    let mut g = pod(2);
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let turtle = enters(&mut g, catalog::thriving_turtle());
    g.clear_sickness(turtle);
    attack(&mut g, turtle, 1);
    assert_eq!(p1p1(&g, turtle), 1);

    let mut g = pod(2);
    let expert = enters(&mut g, catalog::infestation_expert());
    assert_eq!(tokens(&g, 0), 1);
    g.clear_sickness(expert);
    attack(&mut g, expert, 1);
    assert_eq!(tokens(&g, 0), 2);

    let mut g = pod(2);
    let adversary = ready(&mut g, 0, catalog::labyrinth_adversary());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    flood(&mut g, 0);
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Target(perm(bear))]);
    attack(&mut g, adversary, 1);
    assert!(has(&g, bear, Keyword::CantBlock));
}

/// Shard of Broken Glass mills its own controller.
#[test]
fn shard_of_broken_glass_mills() {
    let mut g = pod(2);
    let shard = ready(&mut g, 0, catalog::shard_of_broken_glass());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: shard, target: bear }).expect("equip");
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (3, 2));
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    attack(&mut g, bear, 1);
    assert_eq!(g.players[0].graveyard.len(), 2);
}

/// Liliana's Spoils: a discard and a black card from five.
#[test]
fn lilianas_spoils_digs_black() {
    let mut g = pod(2);
    let held = g.add_card_to_hand(1, catalog::grizzly_bears());
    let knight = g.add_card_to_library(0, catalog::black_knight());
    g.players[0].library.rotate_right(1);
    script(&mut g, vec![DecisionAnswer::Discard(vec![held]), DecisionAnswer::Cards(vec![knight])]);
    cast(&mut g, catalog::lilianas_spoils(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, held) && in_hand(&g, 0, knight));
}

/// Falkenrath Torturer grows on Humans only.
#[test]
fn falkenrath_torturer_prefers_humans() {
    for (def, grown) in [(catalog::grizzly_bears as fn() -> _, 0), (catalog::pit_keeper, 1)] {
        let mut g = pod(2);
        let torturer = ready(&mut g, 0, catalog::falkenrath_torturer());
        let fodder = ready(&mut g, 0, def());
        script(&mut g, vec![DecisionAnswer::Cards(vec![fodder])]);
        assert!(activate(&mut g, torturer, 0, &[]));
        assert!(has(&g, torturer, Keyword::Flying) && in_graveyard(&g, 0, fodder));
        assert_eq!(p1p1(&g, torturer), grown);
    }
}

/// Lifetap counts opponents' Forests, not yours or their Islands.
#[test]
fn lifetap_taxes_forests() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::lifetap());
    let life = g.players[0].life;
    for (seat, land, gained) in [
        (1, catalog::forest as fn() -> _, 1),
        (2, catalog::forest, 2),
        (1, catalog::island, 2),
        (0, catalog::forest, 2),
    ] {
        let id = ready(&mut g, seat, land());
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, life + gained);
    }
}

/// Spells whose rider reads the creature they just killed.
#[test]
fn removal_riders_find_the_controller() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::mons_goblin_raiders());
    let life = g.players[2].life;
    cast(&mut g, catalog::fodder_launch(), &[perm(bear)]);
    assert!(in_graveyard(&g, 2, bear));
    assert_eq!(g.players[2].life, life - 5);

    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::misthioss_fury(), &[perm(bear)]);
    assert_eq!(g.players[2].life, life - 5, "no Equipment");
    ready(&mut g, 0, catalog::shining_armor());
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::misthioss_fury(), &[perm(bear)]);
    assert_eq!(g.players[2].life, life - 7);

    let gallows = ready(&mut g, 0, catalog::gallows_at_willow_hill());
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    assert!(!activate(&mut g, gallows, 0, &[perm(bear)]), "no Humans to tap");
    for _ in 0..3 {
        ready(&mut g, 0, catalog::pit_keeper());
    }
    assert!(activate(&mut g, gallows, 0, &[perm(bear)]));
    assert!(in_graveyard(&g, 2, bear));
    assert_eq!(tokens(&g, 2), 1);
}

/// Corpsehatch's Spawn make mana.
#[test]
fn corpsehatch_leaves_spawn() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::corpsehatch(), &[perm(bear)]);
    assert!(in_graveyard(&g, 1, bear));
    let spawn = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(tokens(&g, 0), 2);
    assert!(activate(&mut g, spawn, 0, &[]));
    assert_eq!(tokens(&g, 0), 1);
}

/// Drunau Corpse Trawler arms a Zombie.
#[test]
fn drunau_corpse_trawler_arms_zombies() {
    let mut g = pod(2);
    let trawler = enters(&mut g, catalog::drunau_corpse_trawler());
    let zombie = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert!(activate(&mut g, trawler, 0, &[perm(zombie)]));
    assert!(has(&g, zombie, Keyword::Deathtouch));
}

/// Ballista Wielder: whatever it hit can't block, and players are fine too.
#[test]
fn ballista_wielder_pins_what_it_hits() {
    let mut g = pod(2);
    let back = *catalog::ballista_watcher().back_face.unwrap();
    let wielder = ready(&mut g, 0, back);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let other = ready(&mut g, 1, catalog::hill_giant());
    assert!(activate(&mut g, wielder, 0, &[perm(giant)]));
    assert!(has(&g, giant, Keyword::CantBlock) && !has(&g, other, Keyword::CantBlock));
    assert!(activate(&mut g, wielder, 0, &[Target::Player(1)]));
}

/// CR 601.3: Talara's Battalion waits for a green spell.
#[test]
fn talaras_battalion_follows_green() {
    let mut g = pod(2);
    let elf = g.add_card_to_hand(0, catalog::talaras_battalion());
    let attempt = |g: &mut GameState| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: elf,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!attempt(&mut g));
    enters(&mut g, catalog::pit_keeper());
    assert!(!attempt(&mut g), "a black spell is not enough");
    enters(&mut g, catalog::grizzly_bears());
    assert!(attempt(&mut g));
}

/// Deadly Grub hatches only once its time is up.
#[test]
fn deadly_grub_hatches_when_spent() {
    for (left, hatched) in [(3, 0), (0, 1)] {
        let mut g = pod(2);
        let grub = enters(&mut g, catalog::deadly_grub());
        let card = g.battlefield_find_mut(grub).unwrap();
        card.remove_counters(CounterType::Time, 3 - left);
        destroy(&mut g, grub);
        assert_eq!(tokens(&g, 0), hatched, "{left} time counters");
    }
}

/// Purple Worm is {2} cheaper after a death.
#[test]
fn purple_worm_smells_death() {
    for died in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        if died {
            destroy(&mut g, bear);
        }
        let worm = g.add_card_to_hand(0, catalog::purple_worm());
        g.players[0].mana_pool.add(Color::Green, 5);
        g.priority.player_with_priority = 0;
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: worm,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), died);
    }
}

/// Sudden Reclamation takes one of each kind, milled or not.
#[test]
fn sudden_reclamation_takes_a_pair() {
    let mut g = pod(2);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    cast(&mut g, catalog::sudden_reclamation(), &[]);
    assert!(in_hand(&g, 0, bear) && in_graveyard(&g, 0, bolt));
    assert_eq!(g.players[0].hand.len(), 2, "the bear and a milled Island");
}

/// Rona's Vortex bounces, or kicked puts it on the bottom.
#[test]
fn ronas_vortex_kicks_to_the_bottom() {
    for kicked in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::ronas_vortex());
        flood(&mut g, 0);
        let (target, additional_targets) = (Some(perm(bear)), vec![]);
        let action = if kicked {
            GameAction::CastSpellKicked { card_id: id, target, additional_targets, mode: None, x_value: None }
        } else {
            GameAction::CastSpell { card_id: id, target, additional_targets, mode: None, x_value: None }
        };
        g.perform_action(action).unwrap();
        drain_stack(&mut g);
        assert_eq!(in_hand(&g, 1, bear), !kicked);
        assert_eq!(g.players[1].library.last().unwrap().id == bear, kicked);
    }
}

/// CR 122.6: Gnarlbark Elm sheds its counters to shrink something.
#[test]
fn gnarlbark_elm_sheds_counters() {
    let mut g = pod(2);
    let elm = enters(&mut g, catalog::gnarlbark_elm());
    assert_eq!(pt(&g, elm), (1, 2));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, elm, 0, &[perm(bear)]));
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(pt(&g, elm), (3, 4));
    assert!(!activate(&mut g, elm, 0, &[perm(elm)]), "no counters left");
}

/// Urborg Syphon-Mage drains the whole table and gains the sum.
#[test]
fn urborg_syphon_mage_drains_the_table() {
    let mut g = pod(4);
    let mage = ready(&mut g, 0, catalog::urborg_syphon_mage());
    g.add_card_to_hand(0, catalog::island());
    let life = g.players[0].life;
    assert!(activate(&mut g, mage, 0, &[]));
    assert_eq!(g.players[0].life, life + 6);
    assert!((1..4).all(|s| g.players[s].life == life - 2));
}

/// Empyrial Archangel takes your hits (CR 614.9).
#[test]
fn empyrial_archangel_takes_the_hit() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::empyrial_archangel());
    let life = g.players[0].life;
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(g.players[0].life, life);
    assert_eq!(g.battlefield_find(angel).unwrap().damage, 3);
}

/// Dramatic Entrance wants a green creature.
#[test]
fn dramatic_entrance_wants_green() {
    let mut g = pod(2);
    let knight = g.add_card_to_hand(0, catalog::black_knight());
    let wurm = g.add_card_to_hand(0, catalog::deathcoil_wurm());
    script(&mut g, vec![DecisionAnswer::Cards(vec![wurm])]);
    cast(&mut g, catalog::dramatic_entrance(), &[]);
    assert!(has(&g, wurm, Keyword::AssignsDamageAsThoughUnblocked) && in_hand(&g, 0, knight));
}

/// Devastating Summons: X is the lands sacrificed.
#[test]
fn devastating_summons_eats_lands() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::mountain());
    }
    let id = g.add_card_to_hand(0, catalog::devastating_summons());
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
    let made: Vec<_> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.id).collect();
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|&t| pt(&g, t) == (2, 2)));
    assert_eq!(g.players[0].graveyard.len(), 3, "two lands and the spell");
}

/// Conditional statics follow the board.
#[test]
fn conditional_statics_follow_the_board() {
    let mut g = pod(2);
    let stag = enters(&mut g, catalog::saddled_rimestag());
    let crow = ready(&mut g, 0, catalog::thornwatch_scarecrow());
    assert_eq!(pt(&g, stag), (2, 2));
    assert!(has(&g, crow, Keyword::Wither) && !has(&g, crow, Keyword::Vigilance));
    enters(&mut g, catalog::white_knight());
    assert_eq!(pt(&g, stag), (4, 4));
    assert!(has(&g, crow, Keyword::Vigilance));
}

/// Morbid Bloom counts the exiled card's toughness.
#[test]
fn morbid_bloom_reads_the_exiled() {
    let mut g = pod(2);
    let wurm = g.add_card_to_graveyard(1, catalog::craw_wurm());
    cast(&mut g, catalog::morbid_bloom(), &[perm(wurm)]);
    assert!(g.exile.iter().any(|c| c.id == wurm));
    assert_eq!(tokens(&g, 0), 4);
}

/// Demonlord of Ashmouth is exiled without fodder, so undying never helps.
#[test]
fn demonlord_of_ashmouth_wants_fodder() {
    for fed in [false, true] {
        let mut g = pod(2);
        let bear = fed.then(|| ready(&mut g, 0, catalog::grizzly_bears()));
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        let demon = enters(&mut g, catalog::demonlord_of_ashmouth());
        assert_eq!(g.battlefield_find(demon).is_some(), fed);
        assert!(bear.is_none_or(|b| in_graveyard(&g, 0, b)));
    }
}

/// Seer of Stolen Sight surveils once per batch.
#[test]
fn seer_of_stolen_sight_surveils() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::seer_of_stolen_sight());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let top = g.players[0].library[0].id;
    script(&mut g, vec![DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![top] }]);
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, top));
}

/// Blessed Reincarnation swaps a creature for the next one down.
#[test]
fn blessed_reincarnation_swaps() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 2, catalog::craw_wurm());
    let bear = g.add_card_to_library(2, catalog::grizzly_bears());
    cast(&mut g, catalog::blessed_reincarnation(), &[perm(wurm)]);
    assert!(g.exile.iter().any(|c| c.id == wurm));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 2);
    assert_eq!(g.players[2].library.len(), 10, "the misses go back");
}

/// Eldrazi-touched Werewolves transform on mana.
#[test]
fn emerged_werewolves_transform() {
    let mut g = pod(2);
    let bears = [ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::llanowar_elves())];
    let wolf = cast(&mut g, catalog::smoldering_werewolf(), &[]);
    assert!(bears.iter().any(|&b| in_graveyard(&g, 1, b)));
    assert!(activate(&mut g, wolf, 0, &[]));
    assert_eq!(pt(&g, wolf), (6, 4));
    let howler = ready(&mut g, 0, catalog::shrill_howler());
    assert!(activate(&mut g, howler, 0, &[]));
    assert_eq!(pt(&g, howler), (3, 5));
}

/// Undercity Upheaval spreads one counter per creature card in the graveyard.
#[test]
fn undercity_upheaval_spreads() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::grizzly_bears, 3);
    let mine = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant())];
    cast(&mut g, catalog::undercity_upheaval(), &[perm(mine[0]), perm(mine[1])]);
    assert_eq!(mine.iter().map(|&c| p1p1(&g, c)).sum::<u32>(), 3);
    assert!(mine.iter().all(|&c| has(&g, c, Keyword::Vigilance)));
}
