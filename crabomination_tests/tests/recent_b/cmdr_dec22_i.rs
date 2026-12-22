//! `decks::cmdr_dec22_i` — EDHREC-ranked cards, ranks 19,700-21,000.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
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

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: id,
        ability_index: index,
        target,
        x_value: None,
    })
    .expect("loyalty");
    drain_stack(g);
}

fn cast_x(g: &mut GameState, def: CardDefinition, target: Option<Target>, x: u32) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: Some(x),
    })
    .expect(name);
    drain_stack(g);
    id
}

fn back(def: CardDefinition) -> CardDefinition {
    *def.back_face.expect("two faces")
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

fn count(g: &GameState, seat: usize, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).count()
}

fn life(g: &GameState) -> Vec<i32> {
    g.players.iter().map(|p| p.life).collect()
}

fn delta(g: &GameState, before: &[i32]) -> Vec<i32> {
    g.players.iter().zip(before).map(|(p, l)| p.life - l).collect()
}

/// Relic Axe attaches as it enters; the Warrior bonus replaces the plain one.
#[test]
fn equipment_that_attaches_itself() {
    for (equipment, host, size, keyword) in [
        (catalog::relic_axe(), catalog::grizzly_bears(), (3, 3), None),
        (catalog::relic_axe(), catalog::sokenzan_smelter(), (3, 3), None),
        (catalog::relic_axe(), catalog::kargan_dragonlord(), (4, 3), None),
        (catalog::quick_draw_dagger(), catalog::grizzly_bears(), (3, 3), Some(Keyword::FirstStrike)),
    ] {
        let mut g = pod(2);
        let name = (equipment.name, host.name);
        let body = ready(&mut g, 0, host);
        enters(&mut g, equipment);
        assert_eq!(pt(&g, body), size, "{name:?}");
        assert!(keyword.is_none_or(|k| has(&g, body, k)), "{name:?}");
    }
}

/// Auras whose bonus reads the host or the board.
#[test]
fn auras_read_their_host() {
    // Hope Against Hope: per creature you control; first strike on a Human.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::hope_against_hope(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (4, 4));
    assert!(!has(&g, bear, Keyword::FirstStrike));
    // Aerial Modification: the Vehicle is a creature without crew.
    let sentinel = ready(&mut g, 0, catalog::futurist_sentinel());
    cast(&mut g, catalog::aerial_modification(), &[perm(sentinel)]);
    assert_eq!(pt(&g, sentinel), (8, 8));
    assert!(g.computed_permanent(sentinel).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    // Gift of Wrath leaves its Spirit when the host dies.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::gift_of_wrath(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (4, 4));
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    assert_eq!(count(&g, 0, "Spirit"), 1);
}

/// CR 502.3: Paralyze and Sleep with the Fishes hold their creature down;
/// Paralyze's controller may buy it back for {4}.
#[test]
fn paralyze_sells_the_untap() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::paralyze(), &[perm(bear)]);
    assert!(g.battlefield_find(bear).unwrap().tapped);
    g.active_player_idx = 1;
    at(&mut g, TurnStep::Upkeep);
    assert!(g.battlefield_find(bear).unwrap().tapped, "no mana, no untap");
    for _ in 0..4 {
        ready(&mut g, 1, catalog::island());
    }
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    at(&mut g, TurnStep::Upkeep);
    assert!(!g.battlefield_find(bear).unwrap().tapped);
    // On the Aura controller's own upkeep nobody is asked.
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.active_player_idx = 0;
    at(&mut g, TurnStep::Upkeep);
    assert!(g.battlefield_find(bear).unwrap().tapped);
}

/// Artificer's Hex kills whatever wears the hexed Equipment.
#[test]
fn artificers_hex_kills_the_wearer() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let slipper = ready(&mut g, 1, catalog::crystal_slipper());
    cast(&mut g, catalog::artificers_hex(), &[perm(slipper)]);
    at(&mut g, TurnStep::Upkeep);
    assert!(g.battlefield_find(bear).is_some());
    g.battlefield_find_mut(slipper).unwrap().attached_to = Some(bear);
    at(&mut g, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 1, bear));
}

/// Conditional keywords read the live board.
#[test]
fn conditional_keywords_follow_the_board() {
    let mut g = pod(2);
    let crow = ready(&mut g, 0, catalog::blazethorn_scarecrow());
    assert!(!has(&g, crow, Keyword::Haste) && !has(&g, crow, Keyword::Wither));
    ready(&mut g, 0, catalog::hill_giant());
    assert!(has(&g, crow, Keyword::Haste) && !has(&g, crow, Keyword::Wither));
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, crow, Keyword::Wither));

    let frog = ready(&mut g, 0, catalog::leapfrog());
    assert!(!has(&g, frog, Keyword::Flying));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert!(has(&g, frog, Keyword::Flying));

    let faerie = ready(&mut g, 0, catalog::illusion_spinners());
    assert!(has(&g, faerie, Keyword::Hexproof));
    g.battlefield_find_mut(faerie).unwrap().tapped = true;
    assert!(!has(&g, faerie, Keyword::Hexproof));

    let crab = enters(&mut g, catalog::drownyard_behemoth());
    assert!(has(&g, crab, Keyword::Hexproof));

    let sliver = ready(&mut g, 1, catalog::ghostflame_sliver());
    assert!(g.computed_permanent(sliver).unwrap().colors.is_empty());
}

/// Sphinx Sovereign's end step reads whether it's tapped.
#[test]
fn sphinx_sovereign_reads_its_tap() {
    for (tapped, want) in [(false, [3, 0, 0]), (true, [0, -3, -3])] {
        let mut g = pod(3);
        let sphinx = ready(&mut g, 0, catalog::sphinx_sovereign());
        g.battlefield_find_mut(sphinx).unwrap().tapped = tapped;
        let before = life(&g);
        at(&mut g, TurnStep::End);
        assert_eq!(delta(&g, &before), want);
    }
}

/// CR 305.1: Null Profusion counts lands and spells played.
#[test]
fn null_profusion_draws_per_card_played() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::null_profusion());
    let land = g.add_card_to_hand(0, catalog::island());
    g.perform_action(GameAction::PlayLand(land)).expect("land");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 1);
    enters(&mut g, catalog::colossapede());
    assert_eq!(g.players[0].hand.len(), 2);
}

/// Benefaction of Rhonas takes one of each kind at most.
#[test]
fn benefaction_of_rhonas_takes_one_of_each() {
    let mut g = pod(2);
    let bears: Vec<CardId> = (0..2).map(|_| g.add_card_to_library(0, catalog::grizzly_bears())).collect();
    let seal = g.add_card_to_library(0, catalog::durable_handicraft());
    g.players[0].library.rotate_right(3);
    script(&mut g, vec![DecisionAnswer::Cards(vec![bears[0], seal])]);
    cast(&mut g, catalog::benefaction_of_rhonas(), &[]);
    assert_eq!(g.players[0].hand.len(), 2);
    assert!(in_hand(&g, 0, seal));
    // The three milled cards and the sorcery.
    assert_eq!(g.players[0].graveyard.len(), 4);
}

/// Death watchers.
#[test]
fn death_triggers_read_the_dead() {
    // Overgrowth Elemental: 1 life always, a counter for an Elemental.
    let mut g = pod(2);
    let growth = ready(&mut g, 0, catalog::overgrowth_elemental());
    let start = g.players[0].life;
    for def in [catalog::grizzly_bears(), catalog::noxious_hatchling()] {
        let id = ready(&mut g, 0, def);
        destroy(&mut g, id);
    }
    assert_eq!((g.players[0].life, p1p1(&g, growth)), (start + 2, 1));
    // Wayward Disciple sees itself die.
    let mut g = pod(2);
    let disciple = ready(&mut g, 0, back(catalog::pious_evangel()));
    let before = life(&g);
    destroy(&mut g, disciple);
    assert_eq!(delta(&g, &before), [1, -1]);
}

/// CR 603.6 / 105.3: Dread Slaver keeps what it killed, black and a Zombie in
/// addition.
#[test]
fn dread_slaver_enslaves() {
    let mut g = pod(2);
    let slaver = ready(&mut g, 0, catalog::dread_slaver());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    attack(&mut g, slaver, 1);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(bear, slaver)])).expect("block");
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    let c = g.battlefield_find(bear).expect("returned");
    assert_eq!(c.controller, 0);
    let c = g.computed_permanent(bear).unwrap();
    assert!(c.colors.contains(&Color::Black) && c.colors.contains(&Color::Green));
    for t in [crabomination::card::CreatureType::Zombie, crabomination::card::CreatureType::Bear] {
        assert!(c.subtypes().creature_types.contains(&t), "{t:?}");
    }
}

/// Doomgape may eat itself.
#[test]
fn doomgape_feeds_itself() {
    let mut g = pod(2);
    let gape = ready(&mut g, 0, catalog::doomgape());
    let start = g.players[0].life;
    at(&mut g, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 0, gape));
    assert_eq!(g.players[0].life, start + 10);
}

/// Tokens sized as they are made.
#[test]
fn tokens_sized_at_the_mint() {
    // Kin-Tree Invocation: greatest toughness.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::shielded_aether_thief());
    cast(&mut g, catalog::kin_tree_invocation(), &[]);
    let t = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(pt(&g, t), (4, 4));
    // Ghoulcaller's Harvest: half of three, rounded up.
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::ghoulcallers_harvest(), &[]);
    assert_eq!(count(&g, 0, "Zombie"), 2);
    // Chainer's Torment III: half your life rounded up, and it bites.
    let mut g = pod(2);
    g.players[0].life = 9;
    let saga = ready(&mut g, 0, catalog::chainers_torment());
    let body = catalog::chainers_torment().saga_chapters[2].1.clone();
    g.resolve_effect(&body, &EffectContext::for_ability(saga, 0, None)).unwrap();
    let t = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!((pt(&g, t), g.players[0].life), ((5, 5), 4));
}

/// CR 508.4: the Devil arrives attacking; Maestros Diabolist only without one.
#[test]
fn devils_arrive_attacking() {
    let mut g = pod(2);
    let diabolist = ready(&mut g, 0, catalog::maestros_diabolist());
    attack(&mut g, diabolist, 1);
    assert_eq!(count(&g, 0, "Devil"), 1);
    let devil = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert!(g.attacking().iter().any(|a| a.attacker == devil));
    let mut g = pod(2);
    let diabolist = ready(&mut g, 0, catalog::maestros_diabolist());
    let body = catalog::pugnacious_pugilist().triggered_abilities[0].effect.clone();
    g.resolve_effect(&body, &EffectContext::for_ability(diabolist, 0, None)).unwrap();
    attack(&mut g, diabolist, 1);
    assert_eq!(count(&g, 0, "Devil"), 1);
}

/// CR 601.2f: Graveyard Shift has flash at five mana values.
#[test]
fn graveyard_shift_gains_flash() {
    for (kinds, ok) in [(4, false), (5, true)] {
        let mut g = pod(2);
        let pool = [
            catalog::island(),
            catalog::savannah_lions(),
            catalog::grizzly_bears(),
            catalog::hill_giant(),
            catalog::colossapede(),
        ];
        let mut bear = None;
        for def in pool.into_iter().take(kinds) {
            let is_bear = def.name == "Grizzly Bears";
            let id = g.add_card_to_graveyard(0, def);
            if is_bear {
                bear = Some(id);
            }
        }
        g.active_player_idx = 1;
        let id = g.add_card_to_hand(0, catalog::graveyard_shift());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: bear.map(perm),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), ok, "{kinds} mana values: {cast:?}");
    }
}

/// CR 118.9: Stalwart Valkyrie's price is a creature card, not any card.
#[test]
fn stalwart_valkyrie_exiles_a_creature_card() {
    for (def, ok) in [(catalog::island(), false), (catalog::grizzly_bears(), true)] {
        let mut g = pod(2);
        let fuel = g.add_card_to_graveyard(0, def);
        let id = g.add_card_to_hand(0, catalog::stalwart_valkyrie());
        g.players[0].mana_pool.add(Color::White, 2);
        let cast = g.perform_action(GameAction::CastSpellAlternative {
            card_id: id,
            pitch_card: None,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), ok, "{cast:?}");
        assert_eq!(g.exile.iter().any(|c| c.id == fuel), ok);
    }
}

/// Regent's Authority swaps modes on a legendary creature.
#[test]
fn regents_authority_favors_legends() {
    for (def, size, counter) in [(catalog::grizzly_bears(), (4, 4), 0), (catalog::isamaru_hound_of_konda(), (4, 4), 1)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        cast(&mut g, catalog::regents_authority(), &[perm(id)]);
        assert_eq!((pt(&g, id), p1p1(&g, id)), (size, counter));
    }
}

/// Vivien's Talent feeds its planeswalker and lends it a +1.
#[test]
fn viviens_talent_grows_its_walker() {
    let mut g = pod(2);
    let jiang = ready(&mut g, 0, catalog::jiang_yanggu());
    cast(&mut g, catalog::viviens_talent(), &[perm(jiang)]);
    let loyal = |g: &GameState| g.battlefield_find(jiang).unwrap().counter_count(CounterType::Loyalty);
    let start = loyal(&g);
    enters(&mut g, catalog::colossapede());
    assert_eq!(loyal(&g), start + 1);
    loyalty(&mut g, jiang, 3, None);
    assert_eq!(loyal(&g), start + 2);
}

/// Jiang Yanggu makes one Mowu, not two.
#[test]
fn jiang_yanggu_has_one_mowu() {
    let mut g = pod(2);
    let jiang = ready(&mut g, 0, catalog::jiang_yanggu());
    for _ in 0..2 {
        g.battlefield_find_mut(jiang).unwrap().loyalty_uses_this_turn = 0;
        loyalty(&mut g, jiang, 1, None);
    }
    assert_eq!(count(&g, 0, "Mowu"), 1);
}

/// Sorin's −8 arms every Vampire you control.
#[test]
fn sorin_vampire_lord_arms_vampires() {
    let mut g = pod(2);
    let sorin = ready(&mut g, 0, catalog::sorin_vampire_lord());
    g.battlefield_find_mut(sorin).unwrap().add_counters(CounterType::Loyalty, 8);
    let vampire = ready(&mut g, 0, catalog::skymarch_bloodletter());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    loyalty(&mut g, sorin, 2, None);
    assert!(activate(&mut g, vampire, 0, &[perm(bear)]));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// CR 603.7: Sudden Disappearance is one player's nonlands, back at the next
/// end step.
#[test]
fn sudden_disappearance_is_one_end_step() {
    let mut g = pod(3);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let land = ready(&mut g, 1, catalog::island());
    let other = ready(&mut g, 2, catalog::sol_ring());
    cast(&mut g, catalog::sudden_disappearance(), &[Target::Player(1)]);
    assert!(g.battlefield_find(ring).is_none());
    assert!(g.battlefield_find(land).is_some() && g.battlefield_find(other).is_some());
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(ring).is_some_and(|c| c.controller == 1));
}

/// Din of the Fireherd counts its own Elemental, which is both colors.
#[test]
fn din_of_the_fireherd_counts_its_elemental() {
    let mut g = pod(2);
    let creatures: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let lands: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::forest())).collect();
    cast(&mut g, catalog::din_of_the_fireherd(), &[Target::Player(1)]);
    let left = |ids: &[CardId]| ids.iter().filter(|i| g.battlefield_find(**i).is_some()).count();
    assert_eq!((left(&creatures), left(&lands)), (1, 1));
}

/// Feudkiller's Verdict asks for more life than *an* opponent.
#[test]
fn feudkillers_verdict_beats_one_opponent() {
    for (lowest, giants) in [(50, 0), (49, 1)] {
        let mut g = pod(3);
        g.players[0].life = 40;
        g.players[1].life = 80;
        g.players[2].life = lowest;
        cast(&mut g, catalog::feudkillers_verdict(), &[]);
        assert_eq!(count(&g, 0, "Giant Warrior"), giants);
    }
}

/// Seismic Wave's two targets are independent.
#[test]
fn seismic_wave_hits_one_opponents_board() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::llanowar_elves());
    let b = ready(&mut g, 2, catalog::llanowar_elves());
    let before = life(&g);
    cast(&mut g, catalog::seismic_wave(), &[Target::Player(1), Target::Player(2)]);
    assert_eq!(delta(&g, &before), [0, -2, 0]);
    assert!(g.battlefield_find(a).is_some() && g.battlefield_find(b).is_none());
}

/// Soul of Emancipation pays each destroyed permanent's controller an Angel.
#[test]
fn soul_of_emancipation_pays_in_angels() {
    let mut g = pod(3);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Target(perm(ring)), DecisionAnswer::Target(perm(bear))]);
    enters(&mut g, catalog::soul_of_emancipation());
    assert!(in_graveyard(&g, 1, ring) && in_graveyard(&g, 2, bear));
    assert_eq!([count(&g, 1, "Angel"), count(&g, 2, "Angel")], [1, 1]);
}

/// Mysterious Tome flips each time it's read.
#[test]
fn mysterious_tome_turns_its_pages() {
    let mut g = pod(2);
    let tome = ready(&mut g, 0, catalog::mysterious_tome());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, tome, 0, &[]));
    assert_eq!(g.battlefield_find(tome).unwrap().definition.name, "Chilling Chronicle");
    g.battlefield_find_mut(tome).unwrap().tapped = false;
    assert!(activate(&mut g, tome, 0, &[perm(bear)]));
    assert!(g.battlefield_find(bear).unwrap().tapped);
    assert_eq!(g.battlefield_find(tome).unwrap().definition.name, "Mysterious Tome");
}

/// CR 702.80: Noxious Hatchling sheds on black and on green, twice for a spell
/// that is both.
#[test]
fn noxious_hatchling_sheds_by_color() {
    let mut g = pod(2);
    let hatchling = enters(&mut g, catalog::noxious_hatchling());
    assert_eq!(pt(&g, hatchling), (2, 2));
    enters(&mut g, catalog::colossapede());
    assert_eq!(pt(&g, hatchling), (3, 3));
    cast(&mut g, catalog::kin_tree_invocation(), &[]);
    assert_eq!(pt(&g, hatchling), (5, 5));
}

/// CR 702.16: Spare from Evil ignores Humans.
#[test]
fn spare_from_evil_keeps_monsters_off() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let monster = ready(&mut g, 1, catalog::hill_giant());
    let human = ready(&mut g, 1, catalog::mycologist());
    cast(&mut g, catalog::spare_from_evil(), &[]);
    for (blocker, ok) in [(monster, false), (human, true)] {
        let mut g = g.clone();
        attack(&mut g, mine, 1);
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        assert_eq!(g.perform_action(GameAction::DeclareBlockers(vec![(blocker, mine)])).is_ok(), ok);
    }
}

/// CR 702.33d: Stall for Time stuns only when kicked.
#[test]
fn stall_for_time_stuns_when_kicked() {
    for kicked in [false, true] {
        let mut g = pod(2);
        let a = ready(&mut g, 1, catalog::grizzly_bears());
        let b = ready(&mut g, 1, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::stall_for_time());
        flood(&mut g, 0);
        let (target, additional_targets) = (Some(perm(a)), vec![perm(b)]);
        let action = if kicked {
            GameAction::CastSpellKicked { card_id: id, target, additional_targets, mode: None, x_value: None }
        } else {
            GameAction::CastSpell { card_id: id, target, additional_targets, mode: None, x_value: None }
        };
        g.perform_action(action).expect("stall");
        drain_stack(&mut g);
        for c in [a, b] {
            let c = g.battlefield_find(c).unwrap();
            assert!(c.tapped);
            assert_eq!(c.counter_count(CounterType::Stun), u32::from(kicked));
        }
        assert_eq!(g.players[0].hand.len(), 1);
    }
}

/// Slimy Piper's bigger pump replaces the smaller one.
#[test]
fn slimy_piper_wants_a_crowd() {
    for (others, size) in [(2, (3, 2)), (3, (4, 3))] {
        let mut g = pod(2);
        let piper = ready(&mut g, 0, catalog::slimy_piper());
        for _ in 0..others {
            ready(&mut g, 0, catalog::grizzly_bears());
        }
        attack(&mut g, piper, 1);
        assert_eq!(pt(&g, piper), size);
    }
}

/// CR 702.87: Kargan Dragonlord breathes fire only from level 8.
#[test]
fn kargan_dragonlord_levels() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::kargan_dragonlord());
    for (level, size, fire) in [(3, (2, 2), false), (4, (4, 4), false), (8, (8, 8), true)] {
        g.battlefield_find_mut(lord).unwrap().counters.insert(CounterType::Level, level);
        assert_eq!(pt(&g, lord), size, "level {level}");
        assert_eq!(activate(&mut g, lord, 1, &[]), fire, "level {level}");
    }
}

/// Blossom Prancer consoles a miss; Garruk's +1 digs one card.
#[test]
fn digs_and_misses() {
    for (hit, gained) in [(true, 0), (false, 4)] {
        let mut g = pod(2);
        let answer = if hit {
            let c = g.add_card_to_library(0, catalog::grizzly_bears());
            g.players[0].library.rotate_right(1);
            Some(c)
        } else {
            None
        };
        script(&mut g, vec![DecisionAnswer::Search(answer)]);
        let start = g.players[0].life;
        enters(&mut g, catalog::blossom_prancer());
        assert_eq!(g.players[0].life, start + gained);
        assert_eq!(g.players[0].hand.len(), usize::from(hit));
    }
    for (def, taken) in [(catalog::grizzly_bears(), true), (catalog::island(), false)] {
        let mut g = pod(2);
        let garruk = ready(&mut g, 0, catalog::garruk_savage_herald());
        let top = g.add_card_to_library(0, def);
        g.players[0].library.rotate_right(1);
        loyalty(&mut g, garruk, 0, None);
        assert_eq!(in_hand(&g, 0, top), taken);
        assert_eq!(g.players[0].library.last().is_some_and(|c| c.id == top), !taken);
    }
}

/// Tandem Takedown: one or two biters, each a hair bigger.
#[test]
fn tandem_takedown_bites_together() {
    for biters in [1usize, 2] {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let mut targets = vec![perm(wurm)];
        for _ in 0..biters {
            let b = ready(&mut g, 0, catalog::grizzly_bears());
            targets.push(perm(b));
        }
        cast(&mut g, catalog::tandem_takedown(), &targets);
        assert_eq!(in_graveyard(&g, 1, wurm), biters == 2, "{biters} biters on a 6/4");
    }
}

/// Eddytrail Hawk's energy lifts another attacker.
#[test]
fn eddytrail_hawk_spends_energy() {
    let mut g = pod(2);
    let hawk = enters(&mut g, catalog::eddytrail_hawk());
    assert_eq!(g.players[0].energy, 2);
    g.clear_sickness(hawk);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let hit = |a| Attack { attacker: a, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![hit(hawk), hit(bear)])).expect("attack");
    drain_stack(&mut g);
    assert!(has(&g, bear, Keyword::Flying));
    assert_eq!(g.players[0].energy, 1);
}

/// Spells that move a number of things.
#[test]
fn small_spells() {
    let mut g = pod(2);
    let seals = [catalog::durable_handicraft(), catalog::null_profusion()];
    for def in seals {
        ready(&mut g, 1, def);
    }
    let start = g.players[0].life;
    cast(&mut g, catalog::paraselene(), &[]);
    assert_eq!(g.players[0].life, start + 2);

    let thief = ready(&mut g, 1, catalog::shielded_aether_thief());
    let id = g.add_card_to_hand(0, catalog::torch_breath());
    for p in &mut g.players {
        p.mana_pool = Default::default();
    }
    // X = 4 costs {4}{R}; the blue target takes {2} off.
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(perm(thief)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(4),
    })
    .expect("torch breath");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, thief));

    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::island());
    }
    cast_x(&mut g, catalog::mind_shatter(), Some(Target::Player(1)), 2);
    assert_eq!(g.players[1].hand.len(), 1);
}
