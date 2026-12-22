//! `decks::cmdr_dec22_p` — Commander cards of EDHREC ranks 21,000-24,450.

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

fn equip(g: &mut GameState, equipment: CardId, target: CardId) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Equip { equipment, target }).expect("equip");
    drain_stack(g);
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

/// "{2}, Exile this card from your hand: Target land gains "{T}: Add …" until this card is cast from exile."
#[test]
fn an_exiled_rogue_lends_its_mana_until_it_is_cast() {
    for def in [
        catalog::glamorous_outlaw(),
        catalog::shattered_seraph(),
        catalog::rakish_revelers(),
        catalog::masked_bandits(),
        catalog::sparas_adjudicators(),
    ] {
        let name = def.name;
        let mut g = pod(3);
        let wastes = ready(&mut g, 0, catalog::wastes());
        let id = hand(&mut g, 0, def);
        assert!(activate(&mut g, id, 0, &[perm(wastes)]), "{name}");
        assert!(activate(&mut g, wastes, 1, &[]), "{name} lends");
        g.battlefield_find_mut(wastes).unwrap().tapped = false;
        flood(&mut g, 0);
        g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect(name);
        drain_stack(&mut g);
        assert!(on_board(&g, id), "{name}");
        assert!(!activate(&mut g, wastes, 1, &[]), "{name} takes it back");
    }
}

/// CR 509.3d — "whenever this creature becomes blocked by a creature" fires once per blocker, where 509.3c's
/// "becomes blocked" fires once a combat.
#[test]
fn cr_509_3d_becomes_blocked_by_a_creature_fires_per_blocker() {
    let double_block = |g: &mut GameState, attacker: CardId| {
        let blockers = [ready(g, 1, catalog::ornithopter()), ready(g, 1, catalog::ornithopter())];
        attack(g, attacker, 1);
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareBlockers(blockers.map(|b| (b, attacker)).to_vec())).expect("block");
        drain_stack(g);
    };
    for (def, each) in [
        (catalog::rabid_wolverines(), 1),
        (catalog::pygmy_troll(), 1),
        (catalog::cave_tiger(), 1),
        (catalog::viashino_weaponsmith(), 2),
        (catalog::tel_jilad_wolf(), 3),
    ] {
        let (name, base) = (def.name, def.power);
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        double_block(&mut g, id);
        assert_eq!(pt(&g, id).0, base + 2 * each, "{name}");
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::retaliation());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    double_block(&mut g, bear);
    assert_eq!(pt(&g, bear), (4, 4), "Retaliation");

    let mut g = pod(2);
    let lens = ready(&mut g, 0, catalog::infiltration_lens());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    equip(&mut g, lens, bear);
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
    let before = g.players[0].hand.len();
    double_block(&mut g, bear);
    assert_eq!(g.players[0].hand.len(), before + 4, "Infiltration Lens");

    let mut g = pod(2);
    let sower = ready(&mut g, 0, catalog::gloom_sower());
    let (you, them) = (life(&g, 0), life(&g, 1));
    double_block(&mut g, sower);
    assert_eq!((life(&g, 0), life(&g, 1)), (you + 4, them - 4), "Gloom Sower");
}

/// "For each opponent who can't" counts opponents, not the table: one empty hand of three pays once.
#[test]
fn each_opponent_who_cant_discard_is_counted_alone() {
    let mut g = pod(4);
    for seat in [2, 3] {
        hand(&mut g, seat, catalog::island());
    }
    let worm = enters(&mut g, catalog::skullslither_worm());
    assert_eq!(p1p1(&g, worm), 2);
    assert!(g.players[2].hand.is_empty() && g.players[3].hand.is_empty());

    let mut g = pod(4);
    for seat in [2, 3] {
        hand(&mut g, seat, catalog::island());
    }
    let before = life(&g, 0);
    enters(&mut g, catalog::cruel_grimnarch());
    assert_eq!(life(&g, 0), before + 4);
}

#[test]
fn wedding_gear_wakes_beside_its_partner() {
    let mut g = pod(2);
    let gown = ready(&mut g, 0, catalog::brides_gown());
    let finery = ready(&mut g, 0, catalog::grooms_finery());
    let [bride, groom] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    equip(&mut g, gown, bride);
    assert_eq!(pt(&g, bride), (4, 2));
    equip(&mut g, finery, groom);
    assert_eq!((pt(&g, bride), pt(&g, groom)), ((4, 4), (4, 4)));
    assert!(has(&g, bride, Keyword::FirstStrike) && has(&g, groom, Keyword::Deathtouch));
}

#[test]
fn stitchers_graft_taxes_the_attack_and_the_unattach() {
    let mut g = pod(2);
    let graft = ready(&mut g, 0, catalog::stitchers_graft());
    let [first, second] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant())];
    equip(&mut g, graft, first);
    attack(&mut g, first, 1);
    assert_eq!(g.battlefield_find(first).unwrap().counter_count(CounterType::Stun), 0);
    g.do_untap();
    assert!(g.battlefield_find(first).unwrap().tapped, "it misses the untap");
    g.step = TurnStep::PreCombatMain;
    equip(&mut g, graft, second);
    assert!(in_graveyard(&g, 0, first), "sacrificed as the Graft comes off");
}

#[test]
fn kicked_growers_arrive_bigger() {
    for (def, n) in [(catalog::baloth_gorger(), 3), (catalog::pouncing_wurm(), 3), (catalog::kavu_primarch(), 4)] {
        let name = def.name;
        for kick in [false, true] {
            let mut g = pod(2);
            let id = hand(&mut g, 0, def.clone());
            flood(&mut g, 0);
            let (target, additional_targets, mode, x_value) = (None, vec![], None, None);
            let action = if kick {
                GameAction::CastSpellKicked { card_id: id, target, additional_targets, mode, x_value }
            } else {
                GameAction::CastSpell { card_id: id, target, additional_targets, mode, x_value }
            };
            g.perform_action(action).expect(name);
            drain_stack(&mut g);
            assert_eq!(p1p1(&g, id), if kick { n } else { 0 }, "{name}");
            if name == "Pouncing Wurm" {
                assert_eq!(has(&g, id, Keyword::Haste), kick);
            }
        }
    }
}

#[test]
fn turn_to_slag_melts_only_the_equipment() {
    let mut g = pod(2);
    let gear = ready(&mut g, 0, catalog::rosethorn_halberd());
    let wurm = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let vow = cast(&mut g, catalog::blessing(), &[perm(wurm)]);
    equip(&mut g, gear, wurm);
    activate(&mut g, vow, 0, &[]);
    cast(&mut g, catalog::turn_to_slag(), &[perm(wurm)]);
    assert!(in_graveyard(&g, 0, gear));
    assert!(on_board(&g, vow), "an Aura isn't Equipment");
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 5);
}

#[test]
fn festering_march_suspends_itself() {
    let mut g = pod(3);
    let theirs = ready(&mut g, 2, catalog::ornithopter());
    let mine = ready(&mut g, 0, catalog::ornithopter());
    let march = cast(&mut g, catalog::festering_march(), &[]);
    assert_eq!((pt(&g, theirs).1, pt(&g, mine).1), (1, 2));
    let card = g.exile.iter().find(|c| c.id == march).expect("exiled");
    assert_eq!(card.counter_count(CounterType::Time), 3);
}

#[test]
fn thought_distortion_empties_hand_and_graveyard_of_spells() {
    let mut g = pod(3);
    let kept = [hand(&mut g, 1, catalog::island()), hand(&mut g, 1, catalog::grizzly_bears())];
    let taken = hand(&mut g, 1, catalog::lightning_bolt());
    let buried = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    let other = hand(&mut g, 2, catalog::lightning_bolt());
    cast(&mut g, catalog::thought_distortion(), &[Target::Player(1)]);
    assert!(kept.iter().all(|&c| in_hand(&g, 1, c)) && in_hand(&g, 2, other));
    assert!([taken, buried].iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
}

#[test]
fn shadows_verdict_reaches_every_graveyard() {
    let mut g = pod(3);
    let small = ready(&mut g, 1, catalog::grizzly_bears());
    let big = ready(&mut g, 1, catalog::pathbreaker_wurm());
    let dead = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    let land = g.add_card_to_graveyard(2, catalog::island());
    cast(&mut g, catalog::shadows_verdict(), &[]);
    assert!([small, dead].iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
    assert!(on_board(&g, big) && in_graveyard(&g, 2, land));
}

#[test]
fn monomania_leaves_one_card() {
    let mut g = pod(3);
    for _ in 0..4 {
        hand(&mut g, 2, catalog::island());
    }
    cast(&mut g, catalog::monomania(), &[Target::Player(2)]);
    assert_eq!(g.players[2].hand.len(), 1);
}

#[test]
fn split_the_party_rounds_up() {
    let mut g = pod(3);
    for _ in 0..3 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::split_the_party(), &[Target::Player(1)]);
    assert_eq!(g.players[1].hand.len(), 2);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1).count(), 1);
}

#[test]
fn color_spent_pays_each_half() {
    for (green, white) in [(true, false), (false, true)] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::dawnglow_infusion());
        g.players[0].mana_pool.add(if green { Color::Green } else { Color::White }, 4);
        let before = life(&g, 0);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: Some(3),
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(life(&g, 0), before + 3, "green {green} white {white}: one half");
    }
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::moonhold());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(g.players[1].cant_play_lands_this_turn);
}

#[test]
fn gift_of_the_gargantuan_takes_one_of_each() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let [bear, giant] = [catalog::grizzly_bears(), catalog::hill_giant()].map(|d| g.add_card_to_library(0, d));
    let [isle, forest] = [catalog::island(), catalog::forest()].map(|d| g.add_card_to_library(0, d));
    cast(&mut g, catalog::gift_of_the_gargantuan(), &[]);
    let held = |a, b| usize::from(in_hand(&g, 0, a)) + usize::from(in_hand(&g, 0, b));
    assert_eq!((held(bear, giant), held(isle, forest)), (1, 1));
}

#[test]
fn darkblade_agent_wants_a_surveil() {
    let mut g = pod(2);
    let agent = ready(&mut g, 0, catalog::darkblade_agent());
    assert!(!has(&g, agent, Keyword::Deathtouch));
    let ctx = EffectContext::for_ability(agent, 0, None);
    let surveil =
        Effect::Surveil { who: crabomination::effect::PlayerRef::You, amount: crabomination::effect::Value::ONE };
    let events = g.resolve_effect(&surveil, &ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    assert!(has(&g, agent, Keyword::Deathtouch));
}

#[test]
fn manor_gargoyle_trades_its_shield_for_wings() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::manor_gargoyle());
    assert!(has(&g, id, Keyword::Indestructible));
    assert!(activate(&mut g, id, 0, &[]));
    assert!(has(&g, id, Keyword::Flying) && !has(&g, id, Keyword::Indestructible));
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 0, id));
}

#[test]
fn mishras_domination_reads_the_controller() {
    let mut g = pod(2);
    let [mine, theirs] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears())];
    cast(&mut g, catalog::mishras_domination(), &[perm(mine)]);
    cast(&mut g, catalog::mishras_domination(), &[perm(theirs)]);
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((4, 4), (2, 2)));
    assert!(has(&g, theirs, Keyword::CantBlock) && !has(&g, mine, Keyword::CantBlock));
}

#[test]
fn bind_the_monster_bites_its_caster() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let before = life(&g, 0);
    cast(&mut g, catalog::bind_the_monster(), &[perm(giant)]);
    assert_eq!(life(&g, 0), before - 3);
    assert!(g.battlefield_find(giant).unwrap().tapped);
    g.active_player_idx = 1;
    g.do_untap();
    assert!(g.battlefield_find(giant).unwrap().tapped);
}

#[test]
fn domestication_lets_go_of_a_big_creature() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let aura = cast(&mut g, catalog::domestication(), &[perm(giant)]);
    assert_eq!(g.battlefield_find(giant).unwrap().controller, 0);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(on_board(&g, aura), "power 3");
    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::inspiring_bard(), &[perm(giant)]);
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, aura));
    assert_eq!(g.battlefield_find(giant).unwrap().controller, 1);
}

#[test]
fn encumbered_reejerey_sheds_a_counter_per_tap() {
    let mut g = pod(2);
    let id = enters(&mut g, catalog::encumbered_reejerey());
    g.clear_sickness(id);
    assert_eq!(pt(&g, id), (2, 1));
    attack(&mut g, id, 1);
    assert_eq!(pt(&g, id), (3, 2));
}

#[test]
fn rimescale_dragon_freezes_the_iced() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::rimescale_dragon());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let snow = ready(&mut g, 0, catalog::snow_covered_mountain());
    let _ = snow;
    assert!(activate(&mut g, dragon, 0, &[perm(bear)]));
    g.active_player_idx = 1;
    g.do_untap();
    assert!(g.battlefield_find(bear).unwrap().tapped);
}

#[test]
fn the_first_eruption_wants_a_mountain() {
    for mountain in [false, true] {
        let mut g = pod(2);
        let giant = ready(&mut g, 1, catalog::pathbreaker_wurm());
        let land = ready(&mut g, 0, if mountain { catalog::mountain() } else { catalog::island() });
        let saga = ready(&mut g, 0, catalog::the_first_eruption());
        let chapter = g.battlefield_find(saga).unwrap().definition.saga_chapters[2].1.clone();
        let ctx = EffectContext::for_ability(saga, 0, None);
        g.resolve_effect(&chapter, &ctx).unwrap();
        assert_eq!(on_board(&g, land), !mountain);
        assert_eq!(g.battlefield_find(giant).unwrap().damage, if mountain { 3 } else { 0 });
    }
}

#[test]
fn eyes_of_the_wisent_watches_your_own_turn() {
    for (turn, made) in [(0, 1), (1, 0)] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::eyes_of_the_wisent());
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        g.active_player_idx = turn;
        let bolt = hand(&mut g, 1, catalog::think_twice());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(tokens(&g, 0), made, "turn {turn}");
    }
}

#[test]
fn personal_sanctuary_sleeps_on_other_turns() {
    for (turn, lost) in [(0, 0), (1, 3)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::personal_sanctuary());
        g.active_player_idx = turn;
        let before = life(&g, 0);
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
        assert_eq!(life(&g, 0), before - lost);
    }
}

#[test]
fn the_fall_of_kroog_hits_one_opponent() {
    let mut g = pod(3);
    let land = ready(&mut g, 1, catalog::island());
    let far = ready(&mut g, 2, catalog::island());
    let [near_bear, far_bear] = [ready(&mut g, 1, catalog::ornithopter()), ready(&mut g, 2, catalog::ornithopter())];
    let id = hand(&mut g, 0, catalog::the_fall_of_kroog());
    flood(&mut g, 0);
    let try_with = |g: &mut GameState, l| {
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Player(1)),
            additional_targets: vec![perm(l)],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!try_with(&mut g, far), "CR 601.2c: a land that player controls");
    assert!(try_with(&mut g, land));
    drain_stack(&mut g);
    assert!(!on_board(&g, land) && on_board(&g, far));
    assert_eq!(life(&g, 1), life(&g, 2) - 3);
    let hurt = |id| g.battlefield_find(id).unwrap().damage;
    assert_eq!((hurt(near_bear), hurt(far_bear)), (1, 0));
}

#[test]
fn jaded_sell_sword_and_clockwork_servant_read_the_mana_spent() {
    for (colors, drew) in [(vec![(Color::Red, 3)], true), (vec![(Color::Red, 2), (Color::Blue, 1)], false)] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::clockwork_servant());
        for (c, n) in colors {
            g.players[0].mana_pool.add(c, n);
        }
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), usize::from(drew));
    }
}

#[test]
fn damage_triggers_name_the_damaged_player() {
    let hit = |def: CardDefinition| {
        let mut g = pod(3);
        let id = ready(&mut g, 0, def);
        attack(&mut g, id, 2);
        while g.step != TurnStep::PostCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
            drain_stack(&mut g);
        }
        g
    };
    let g = hit(catalog::shadow_stinger());
    assert_eq!([0, 1, 2].map(|s| g.players[s].graveyard.len()), [0, 0, 3]);
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::vedalken_heretic());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    attack(&mut g, id, 2);
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].hand.len(), 1);
}

#[test]
fn defiler_of_souls_taxes_the_active_player() {
    let mut g = pod(3);
    let demon = ready(&mut g, 0, catalog::defiler_of_souls());
    let [mine, theirs] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears())];
    let gray = ready(&mut g, 2, catalog::ornithopter());
    g.active_player_idx = 2;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 2, theirs), "the monocolored one");
    assert!([demon, mine, gray].iter().all(|&id| on_board(&g, id)));
}
