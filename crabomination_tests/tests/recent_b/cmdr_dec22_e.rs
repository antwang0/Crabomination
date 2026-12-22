//! `decks::cmdr_dec22_e` — EDHREC-ranked Commander commons no list had yet.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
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

fn activate(g: &mut GameState, id: CardId, target: Option<Target>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn at(g: &mut GameState, step: TurnStep) {
    g.step = step;
    g.fire_step_triggers(step);
    drain_stack(g);
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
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

/// "As long as you control another …" doesn't count the creature itself or an
/// opponent's.
#[test]
fn tribal_keywords_need_your_own_second_member() {
    for (def, friend, keyword) in [
        (catalog::expedition_skulker(), catalog::weaselback_redcap(), None),
        (catalog::expedition_skulker(), catalog::inkfathom_infiltrator(), Some(Keyword::Deathtouch)),
        (catalog::shaper_apprentice(), catalog::inkfathom_infiltrator(), Some(Keyword::Flying)),
    ] {
        for seat in [0, 1] {
            let mut g = pod(2);
            let id = ready(&mut g, 0, def.clone());
            ready(&mut g, seat, friend.clone());
            for k in [Keyword::Deathtouch, Keyword::Flying] {
                assert_eq!(has(&g, id, k.clone()), seat == 0 && keyword == Some(k));
            }
        }
    }
}

/// Woodborn Behemoth, Blood-Cursed Knight and Goblin Blast-Runner turn on at
/// their condition, size and keyword together.
#[test]
fn conditional_bodies_grow_with_their_condition() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::woodborn_behemoth());
    for n in 0..8 {
        assert_eq!((pt(&g, beast), has(&g, beast, Keyword::Trample)), ((4, 4), false), "{n} lands");
        ready(&mut g, 0, catalog::forest());
    }
    assert_eq!((pt(&g, beast), has(&g, beast, Keyword::Trample)), ((8, 8), true));

    let knight = ready(&mut g, 0, catalog::blood_cursed_knight());
    assert_eq!((pt(&g, knight), has(&g, knight, Keyword::Lifelink)), ((3, 2), false));
    ready(&mut g, 0, catalog::navigators_ruin());
    assert_eq!((pt(&g, knight), has(&g, knight, Keyword::Lifelink)), ((4, 3), true));

    let goblin = ready(&mut g, 0, catalog::goblin_blast_runner());
    assert_eq!(pt(&g, goblin), (1, 2));
    let extract = ready(&mut g, 0, catalog::moonglove_extract());
    assert!(activate(&mut g, extract, Some(Target::Player(1))));
    assert_eq!((pt(&g, goblin), has(&g, goblin, Keyword::Menace)), ((3, 2), true));
}

/// Two-target burn: the creature takes the first number, the player the second.
#[test]
fn split_burn_hits_creature_and_player() {
    for (def, burned, draws) in [(catalog::hungry_flames(), 3, 0), (catalog::cunning_strike(), 2, 1)] {
        let mut g = pod(3);
        let wall = ready(&mut g, 1, catalog::living_wall());
        let life = g.players[2].life;
        cast(&mut g, def, &[Target::Permanent(wall), Target::Player(2)]);
        assert_eq!(g.battlefield_find(wall).unwrap().damage, burned);
        assert_eq!(g.players[2].life, life - 2);
        assert_eq!(g.players[0].hand.len(), draws);
    }
}

/// Melt Terrain and Structural Distortion bill the land's controller, whoever
/// that is, and take the land.
#[test]
fn land_kill_bills_its_controller() {
    for (def, exiled) in [(catalog::melt_terrain(), false), (catalog::structural_distortion(), true)] {
        let mut g = pod(3);
        let land = ready(&mut g, 2, catalog::forest());
        let life = g.players[2].life;
        cast(&mut g, def, &[Target::Permanent(land)]);
        assert_eq!(g.players[2].life, life - 2);
        assert_eq!(g.players[1].life, life);
        assert_eq!(g.exile.iter().any(|c| c.id == land), exiled);
        assert_eq!(g.players[2].graveyard.iter().any(|c| c.id == land), !exiled);
    }
}

/// Tail Slash's own creature deals the damage and takes none back.
#[test]
fn tail_slash_is_one_sided() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::golden_bear());
    let theirs = ready(&mut g, 1, catalog::hollowhenge_beast());
    cast(&mut g, catalog::tail_slash(), &[Target::Permanent(mine), Target::Permanent(theirs)]);
    assert_eq!(g.battlefield_find(theirs).unwrap().damage, 4);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0);
}

/// Raid end-step triggers wait for an attack.
#[test]
fn navigators_ruin_mills_after_an_attack() {
    for raided in [false, true] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::navigators_ruin());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if raided {
            attack(&mut g, bear, 1);
        }
        at(&mut g, TurnStep::End);
        let milled: usize = (1..3).map(|s| g.players[s].graveyard.len()).sum();
        assert_eq!(milled, if raided { 4 } else { 0 });
    }
}

/// Savage Gorger grows when any opponent lost life this turn, not when its
/// controller did.
#[test]
fn savage_gorger_feeds_on_opponents() {
    for (seat, grown) in [(0, 0), (2, 1)] {
        let mut g = pod(3);
        let gorger = ready(&mut g, 0, catalog::savage_gorger());
        let mage = ready(&mut g, 0, catalog::acolyte_of_xathrid());
        assert!(activate(&mut g, mage, Some(Target::Player(seat))));
        at(&mut g, TurnStep::End);
        assert_eq!(p1p1(&g, gorger), grown);
    }
}

/// Becoming tapped — here by attacking — sets off the Merfolk.
#[test]
fn merfolk_react_to_being_tapped() {
    let mut g = pod(2);
    let vaulter = ready(&mut g, 0, catalog::tributary_vaulter());
    let friend = ready(&mut g, 0, catalog::shaper_apprentice());
    attack(&mut g, vaulter, 1);
    assert_eq!(pt(&g, friend), (4, 1));
    let mut g = pod(2);
    let distracter = ready(&mut g, 0, catalog::wanderwine_distracter());
    let foe = ready(&mut g, 1, catalog::hollowhenge_beast());
    attack(&mut g, distracter, 1);
    assert_eq!(pt(&g, foe), (2, 5));
}

/// Riptide Pilferer's victim is the player it hit.
#[test]
fn riptide_pilferer_picks_the_right_pocket() {
    let mut g = pod(3);
    let thief = ready(&mut g, 0, catalog::riptide_pilferer());
    for seat in 1..3 {
        g.add_card_to_hand(seat, catalog::island());
    }
    attack(&mut g, thief, 2);
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!((g.players[1].hand.len(), g.players[2].hand.len()), (1, 0));
}

/// Sylvok Lifestaff pays out when its bearer dies, to the Equipment's
/// controller.
#[test]
fn sylvok_lifestaff_pays_its_controller() {
    let mut g = pod(2);
    let staff = ready(&mut g, 0, catalog::sylvok_lifestaff());
    let bearer = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(staff).unwrap().attached_to = Some(bearer);
    assert_eq!(pt(&g, bearer), (3, 2));
    let life = g.players[0].life;
    destroy(&mut g, bearer);
    assert_eq!(g.players[0].life, life + 3);
    assert!(g.battlefield_find(staff).is_some());
}

/// Scale Blessing counts the creature it just bolstered.
#[test]
fn scale_blessing_bolsters_first() {
    let mut g = pod(2);
    let small = ready(&mut g, 0, catalog::shaper_apprentice());
    let big = ready(&mut g, 0, catalog::hollowhenge_beast());
    cast(&mut g, catalog::scale_blessing(), &[]);
    assert_eq!((p1p1(&g, small), p1p1(&g, big)), (2, 0));
}

/// Fry is for white or blue only.
#[test]
fn fry_is_colour_picky() {
    for (def, ok) in [(catalog::serra_angel(), true), (catalog::hollowhenge_beast(), false)] {
        let mut g = pod(2);
        let foe = ready(&mut g, 1, def);
        let id = g.add_card_to_hand(0, catalog::fry());
        flood(&mut g, 0);
        let act = GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(foe)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.would_accept(act), ok);
    }
}

/// Kjeldoran Dead can feed itself to its own trigger, or another creature.
#[test]
fn kjeldoran_dead_demands_a_body() {
    let mut g = pod(2);
    let alone = cast(&mut g, catalog::kjeldoran_dead(), &[]);
    assert!(g.battlefield_find(alone).is_none());
}

/// Luminollusk counts colours, not coloured permanents.
#[test]
fn luminollusk_counts_colours() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_cursed_knight());
    ready(&mut g, 0, catalog::serra_angel());
    let life = g.players[0].life;
    cast(&mut g, catalog::luminollusk(), &[]);
    assert_eq!(g.players[0].life, life + 3);
}

// ── decks::cmdr_dec22_f ───────────────────────────────────────

fn loyalty(g: &mut GameState, pw: CardId, index: usize, target: Option<Target>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: pw, ability_index: index, target, x_value: None })
        .expect("loyalty");
    drain_stack(g);
}

/// Nissa, Nature's Artisan's -4 splits the top two: lands onto the
/// battlefield, the rest to hand.
#[test]
fn nissa_natures_artisan_splits_the_top_two() {
    let mut g = pod(2);
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::forest());
    let nissa = ready(&mut g, 0, catalog::nissa_natures_artisan());
    loyalty(&mut g, nissa, 1, None);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Forest"));
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"));
    assert!(g.players[0].library.is_empty());
}

/// Face of Divinity's keywords need a second Aura; an Equipment isn't one.
#[test]
fn face_of_divinity_wants_company() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::face_of_divinity(), &[Target::Permanent(bear)]);
    let axe = ready(&mut g, 0, catalog::marauders_axe());
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(bear);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Lifelink)), ((6, 4), false));
    cast(&mut g, catalog::burrowing(), &[Target::Permanent(bear)]);
    assert!(has(&g, bear, Keyword::Lifelink) && has(&g, bear, Keyword::FirstStrike));
}

/// Enslave takes the creature and its upkeep damage goes to the owner.
#[test]
fn enslave_steals_and_bills_the_owner() {
    let mut g = pod(3);
    let beast = ready(&mut g, 2, catalog::hollowhenge_beast());
    cast(&mut g, catalog::enslave(), &[Target::Permanent(beast)]);
    assert_eq!(g.computed_permanent(beast).unwrap().controller, 0);
    let life = g.players[2].life;
    at(&mut g, TurnStep::Upkeep);
    assert_eq!(g.players[2].life, life - 1);
    assert_eq!(g.players[0].life, life);
}

/// Curse of Chains taps its creature on every player's upkeep.
#[test]
fn curse_of_chains_ticks_every_upkeep() {
    let mut g = pod(3);
    let beast = ready(&mut g, 1, catalog::hollowhenge_beast());
    cast(&mut g, catalog::curse_of_chains(), &[Target::Permanent(beast)]);
    for seat in 0..3 {
        g.battlefield_find_mut(beast).unwrap().tapped = false;
        g.active_player_idx = seat;
        at(&mut g, TurnStep::Upkeep);
        assert!(g.battlefield_find(beast).unwrap().tapped, "seat {seat}'s upkeep");
    }
}

/// Deep Freeze keeps the creature's own colours and types.
#[test]
fn deep_freeze_makes_a_wall() {
    use crabomination::card::CreatureType;
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::deep_freeze(), &[Target::Permanent(angel)]);
    let c = g.computed_permanent(angel).unwrap();
    assert_eq!((c.power, c.toughness), (0, 4));
    assert!(!c.keywords().contains(&Keyword::Flying) && c.keywords().contains(&Keyword::Defender));
    assert!([Color::White, Color::Blue].iter().all(|k| c.colors.contains(k)));
    assert!([CreatureType::Angel, CreatureType::Wall].iter().all(|t| c.subtypes().creature_types.contains(t)));
}

/// Malefic Scythe grows by one each time its bearer dies.
#[test]
fn malefic_scythe_harvests_its_bearer() {
    let mut g = pod(2);
    let scythe = cast(&mut g, catalog::malefic_scythe(), &[]);
    for size in 1..3 {
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(scythe).unwrap().attached_to = Some(bear);
        assert_eq!(pt(&g, bear), (2 + size, 2 + size));
        destroy(&mut g, bear);
    }
}

/// Bubbling Cauldron's second ability takes a Festering Newt and drains the
/// table; any other creature only feeds the first.
#[test]
fn bubbling_cauldron_likes_its_newt() {
    let drain = |def: CardDefinition| {
        let mut g = pod(4);
        let pot = ready(&mut g, 0, catalog::bubbling_cauldron());
        ready(&mut g, 0, def);
        let life = g.players[0].life;
        flood(&mut g, 0);
        let act = GameAction::ActivateAbility {
            card_id: pot,
            ability_index: 1,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        g.perform_action(act).ok().map(|_| {
            drain_stack(&mut g);
            (g.players[0].life - life, life - g.players[3].life)
        })
    };
    assert_eq!(drain(catalog::festering_newt()), Some((12, 4)));
    assert_eq!(drain(catalog::grizzly_bears()), None);
}

/// Ravaging Blaze's second half waits for spell mastery.
#[test]
fn ravaging_blaze_masters_the_controller() {
    for (spells, billed) in [(1, 0), (2, 3)] {
        let mut g = pod(3);
        let wall = ready(&mut g, 2, catalog::living_wall());
        for _ in 0..spells {
            g.add_card_to_graveyard(0, catalog::fry());
        }
        let life = g.players[2].life;
        let id = g.add_card_to_hand(0, catalog::ravaging_blaze());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(wall)),
            additional_targets: vec![],
            mode: None,
            x_value: Some(3),
        })
        .expect("cast");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(wall).unwrap().damage, 3);
        assert_eq!(life - g.players[2].life, billed);
    }
}

/// Celestial Flare's victim picks among creatures in combat only.
#[test]
fn celestial_flare_spares_the_bench() {
    let mut g = pod(2);
    let attacker = ready(&mut g, 0, catalog::hollowhenge_beast());
    let bench = ready(&mut g, 0, catalog::zodiac_rat());
    attack(&mut g, attacker, 1);
    let id = g.add_card_to_hand(1, catalog::celestial_flare());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(attacker).is_none());
    assert!(g.battlefield_find(bench).is_some());
}

/// Fertilid's Favor: the land goes to the targeted player, the counters on
/// your creature.
#[test]
fn fertilids_favor_splits_its_gifts() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let land = g.players[1].library[0].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(land))]));
    cast(&mut g, catalog::fertilids_favor(), &[Target::Player(1), Target::Permanent(bear)]);
    let got = g.battlefield_find(land).expect("fetched");
    assert_eq!((got.controller, got.tapped), (1, true));
    assert_eq!(p1p1(&g, bear), 2);
}

/// Liege of the Pit takes another creature, or 7 life with none.
#[test]
fn liege_of_the_pit_is_hungry() {
    for fed in [true, false] {
        let mut g = pod(2);
        let liege = ready(&mut g, 0, catalog::liege_of_the_pit());
        if fed {
            ready(&mut g, 0, catalog::zodiac_rat());
        }
        let life = g.players[0].life;
        at(&mut g, TurnStep::Upkeep);
        assert_eq!(life - g.players[0].life, if fed { 0 } else { 7 });
        assert_eq!(g.battlefield.len(), 1);
        assert!(g.battlefield_find(liege).is_some());
    }
}

/// Swarm Shambler answers an opponent's spell — not your own — aimed at a
/// creature of yours with a +1/+1 counter.
#[test]
fn swarm_shambler_hears_hostile_spells() {
    for (seat, insects) in [(0, 0), (1, 1)] {
        let mut g = pod(2);
        let shambler = cast(&mut g, catalog::swarm_shambler(), &[]);
        assert_eq!(pt(&g, shambler), (1, 1));
        let id = g.add_card_to_hand(seat, catalog::uncanny_speed());
        flood(&mut g, seat);
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(shambler)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        drain_stack(&mut g);
        assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), insects);
    }
}

/// Augur of Skulls is a sacrifice for your own upkeep only.
#[test]
fn augur_of_skulls_waits_for_your_upkeep() {
    for (seat, step, ok) in [(0, TurnStep::Upkeep, true), (1, TurnStep::Upkeep, false), (0, TurnStep::End, false)] {
        let mut g = pod(2);
        let augur = ready(&mut g, 0, catalog::augur_of_skulls());
        g.active_player_idx = seat;
        g.step = step;
        g.priority.player_with_priority = 0;
        let act = GameAction::ActivateAbility {
            card_id: augur,
            ability_index: 1,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert_eq!(g.would_accept(act), ok, "{seat} {step:?}");
    }
}

/// Wildfire Elemental hears noncombat damage to any opponent, not to you.
#[test]
fn wildfire_elemental_fans_the_flames() {
    for (seat, power) in [(0, 3), (2, 4)] {
        let mut g = pod(3);
        let fire = ready(&mut g, 0, catalog::wildfire_elemental());
        let stone = ready(&mut g, 0, catalog::moonglove_extract());
        assert!(activate(&mut g, stone, Some(Target::Player(seat))));
        assert_eq!(pt(&g, fire), (power, 3));
    }
}
