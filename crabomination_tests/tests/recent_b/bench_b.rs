//! What `phrasebook` found: a card that reads a printed phrase differently from every other card that prints it.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

fn triggers_of(g: &GameState, id: CardId) -> usize {
    g.stack.iter().filter(|s| matches!(s, StackItem::Trigger { source, .. } if *source == id)).count()
}

/// CR 111.1 — "if a card would be put into a graveyard" is no token's business; "a card or token" is.
#[test]
fn a_token_dies_past_what_exiles_cards() {
    let locks: [(fn() -> CardDefinition, bool); 9] = [
        (catalog::leyline_of_the_void, true),
        (catalog::dauthi_voidwalker, true),
        (catalog::anafenza_the_foremost, true),
        (catalog::valgavoth_terror_eater, true),
        (catalog::rest_in_peace, false),
        (catalog::necrodominance, true), // Its controller's graveyard only.
        (catalog::sanctifier_en_vec, true),
        (catalog::dryad_militant, true),
        (catalog::yawgmoths_agenda, true),
    ];
    for (lock, dies) in locks {
        let mut g = pod(2);
        ready(&mut g, 0, lock());
        ready(&mut g, 1, catalog::blood_artist());
        let token = ready(&mut g, 1, catalog::grizzly_bears());
        g.battlefield_find_mut(token).unwrap().is_token = true;
        let was = life(&g, 1);
        destroy(&mut g, token);
        assert_eq!(life(&g, 1) - was, i32::from(dies), "{}", lock().name);
    }
    // One's own, under one's own lock.
    for (lock, dies) in [(catalog::yawgmoths_agenda as fn() -> CardDefinition, 1), (catalog::forbidden_crypt, 1), (catalog::necrodominance, 0)] {
        let mut g = pod(2);
        ready(&mut g, 0, lock());
        ready(&mut g, 0, catalog::blood_artist());
        let token = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(token).unwrap().is_token = true;
        let was = life(&g, 0);
        destroy(&mut g, token);
        assert_eq!(life(&g, 0) - was, dies, "{}", lock().name);
    }
}

/// CR 601.2c — a pump, a tap or a damage before the target's own words ("target creature you control gets +2/+2 ..,
/// then it fights ..") said "any creature", and the words after it were not read.
#[test]
fn a_target_is_what_the_card_calls_it() {
    let mut g = pod(3);
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let [a, b] = [catalog::grizzly_bears, catalog::hill_giant].map(|d| ready(&mut g, 1, d()));
    for fight in [catalog::savage_punch as fn() -> CardDefinition, catalog::joust, catalog::savage_swipe] {
        assert!(may_cast(&g, 0, fight(), &[perm(mine), perm(b)]), "{}", fight().name);
        assert!(!may_cast(&g, 0, fight(), &[perm(a), perm(b)]), "{}", fight().name);
    }
    for (walker_of, index) in [(catalog::tezzeret_master_of_metal as fn() -> CardDefinition, 2), (catalog::angrath_minotaur_pirate, 2)] {
        let id = walker(&mut g, 0, walker_of(), 12);
        for (seat, may) in [(0, false), (1, true), (2, true)] {
            assert_eq!(loyalty(&mut g.clone(), id, index, Some(Target::Player(seat))), may, "{} at {seat}", walker_of().name);
        }
    }
}

/// CR 109.2 — "target creature or Vehicle", "target spell or permanent" are on the battlefield or the stack.
#[test]
fn a_permanent_or_something_else_is_no_buried_card() {
    let mut g = pod(2);
    let dead = bury(&mut g, 1, catalog::hill_giant());
    let live = ready(&mut g, 1, catalog::hill_giant());
    for spell in [catalog::bounce_off as fn() -> CardDefinition, catalog::jeskai_revelation, catalog::artificial_evolution] {
        let rest = if spell().name == "Jeskai Revelation" { vec![Target::Player(1)] } else { vec![] };
        for (id, may) in [(dead, false), (live, true)] {
            let at: Vec<Target> = std::iter::once(perm(id)).chain(rest.clone()).collect();
            assert_eq!(may_cast(&g, 0, spell(), &at), may, "{}", spell().name);
        }
    }
    // The text of a player can't be changed.
    assert!(!may_cast(&g, 0, catalog::artificial_evolution(), &[Target::Player(1)]));
    let id = ready(&mut g, 0, catalog::ethereal_absolution());
    assert!(activate(&mut g, id, 0, &[perm(dead)]));
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// CR 608.2c — "destroy target artifact if its mana value is 2 or less" may name any artifact, and does nothing to the rest.
#[test]
fn if_it_is_asks_as_it_resolves() {
    let mut g = pod(2);
    let [ring, lotus] = [catalog::sol_ring, catalog::gilded_lotus].map(|d| ready(&mut g, 1, d()));
    cast(&mut g, catalog::overload(), &[perm(lotus)]);
    assert!(on_board(&g, lotus));
    cast(&mut g, catalog::overload(), &[perm(ring)]);
    assert!(!on_board(&g, ring));
    let [bear, giant] = [catalog::grizzly_bears, catalog::hill_giant].map(|d| ready(&mut g, 1, d()));
    ready(&mut g, 1, catalog::elvish_warrior());
    // Green is the most common colour.
    cast(&mut g, catalog::barrins_unmaking(), &[perm(giant)]);
    assert!(on_board(&g, giant));
    cast(&mut g, catalog::barrins_unmaking(), &[perm(bear)]);
    assert!(!on_board(&g, bear));
}

/// CR 603.4 — an "if" after the event is asked as it happens; "that targets only Zada" is part of the event.
#[test]
fn no_trigger_where_the_if_is_false() {
    let cases: [(fn() -> CardDefinition, usize, fn() -> CardDefinition); 4] = [
        (catalog::boromir_warden_of_the_tower, 1, catalog::grizzly_bears),
        (catalog::adrenaline_jockey, 1, catalog::grizzly_bears),
        (catalog::zada_hedron_grinder, 0, catalog::divination),
        (catalog::beamsplitter_mage, 0, catalog::divination),
    ];
    for (listener, seat, spell) in cases {
        let mut g = pod(2);
        let id = ready(&mut g, 0, listener());
        ready(&mut g, 0, catalog::grizzly_bears());
        g.active_player_idx = seat;
        announce(&mut g, seat, spell(), &[]);
        assert_eq!(triggers_of(&g, id), 0, "{}", listener().name);
    }
    let mut g = pod(2);
    let zada = ready(&mut g, 0, catalog::zada_hedron_grinder());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(zada)]);
    assert_eq!((pt(&g, zada), pt(&g, bear)), ((6, 6), (5, 5)));
    // Mangara counts two at him; one is no event.
    for n in [1usize, 2] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::mangara_the_diplomat());
        let raid: Vec<_> = (0..n).map(|_| (ready(&mut g, 1, catalog::grizzly_bears()), 0)).collect();
        g.active_player_idx = 1;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        let list = raid
            .iter()
            .map(|&(attacker, seat)| crabomination::game::types::Attack { attacker, target: crabomination::game::types::AttackTarget::Player(seat) })
            .collect();
        g.perform_action(GameAction::DeclareAttackers(list)).unwrap();
        assert_eq!(triggers_of(&g, id), n - 1);
        let held = cards(&g, 0);
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0) - held, n - 1);
    }
}

/// "Whenever you cast an instant or sorcery spell from your hand": a spell out of exile isn't.
#[test]
fn from_your_hand_is_asked_of_the_spell() {
    let from_exile = |g: &mut GameState| {
        let id = g.add_card_to_exile(0, catalog::divination());
        let free = crabomination::effect::Effect::CastWithoutPayingImmediate {
            what: crabomination::effect::Selector::This,
            source_zone: crabomination::card::Zone::Exile,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: false,
        };
        let ctx = crabomination::game::effects::EffectContext::for_ability(id, 0, None);
        script(g, [yes(), yes()]);
        let ev = g.resolve_effect(&free, &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
    };
    let mut g = pod(2);
    let pursuit = ready(&mut g, 0, catalog::cryptic_pursuit());
    let mut h = g.clone();
    from_exile(&mut h);
    assert!(h.stack.iter().any(|s| matches!(s, StackItem::Spell { .. })), "cast");
    assert_eq!(triggers_of(&h, pursuit), 0);
    announce(&mut g, 0, catalog::divination(), &[]);
    assert_eq!(triggers_of(&g, pursuit), 1);
}

/// CR 702.73a — a changeling is a Dinosaur, a Vampire and a Demon to whatever can't be blocked, hurt or targeted by one.
#[test]
fn a_changeling_is_of_the_type_protected_from() {
    let attackers = [
        catalog::river_darter as fn() -> CardDefinition,
        catalog::warren_scourge_elf,
        catalog::baneslayer_angel,
        catalog::katilda_dawnhart_martyr,
        catalog::frost_fair_lure_fish,
        catalog::bog_rats,
    ];
    for attacker in attackers {
        let mut g = pod(2);
        let a = ready(&mut g, 0, attacker());
        let shifter = ready(&mut g, 1, catalog::avian_changeling());
        let bird = ready(&mut g, 1, catalog::storm_crow());
        assert!(attack(&mut g, a, 1));
        assert!(!block(&mut g.clone(), &[(shifter, a)]), "{}", attacker().name);
        assert!(block(&mut g, &[(bird, a)]), "{}", attacker().name);
    }
    // Damage from one is prevented (CR 702.16e), and so is a changeling's pump (CR 702.16b).
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::warren_scourge_elf());
    let shifter = ready(&mut g, 1, catalog::avian_changeling());
    assert!(cast_x_fight(&mut g, shifter, elf));
    assert!(on_board(&g, elf));
}

/// "An Angel card, a Demon card, and/or a Dragon card from among them": a land is none of them, and isn't offered.
#[test]
fn one_of_each_kind_offers_those_kinds() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::island());
    let [angel, dragon] = [catalog::serra_angel, catalog::shivan_dragon].map(|d| on_top(&mut g, 0, d()));
    g.players[0].wants_ui = true;
    let id = hand(&mut g, 0, catalog::kaalia_zenith_seeker());
    flood(&mut g, 0);
    let plain = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(plain).unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let crabomination::decision::Decision::ChooseCards { eligible: Some(mut may), .. } = g.pending_decision.as_ref().unwrap().decision.clone() else {
        panic!("asked for cards")
    };
    may.sort();
    assert_eq!(may, [angel, dragon]);
}

/// Nesting Dragon's token is a Dragon Egg.
#[test]
fn a_dragon_egg_is_an_egg() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nesting_dragon());
    let land = hand(&mut g, 0, catalog::mountain());
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    let egg = tokens(&g, 0)[0];
    assert!(g.battlefield_find(egg).unwrap().definition.has_creature_type(crabomination::card::CreatureType::Egg));
}

/// `a` and `b` fight, by an effect that targets neither.
fn cast_x_fight(g: &mut GameState, a: CardId, b: CardId) -> bool {
    use crabomination::effect::{Effect, Selector};
    let one = |id| Selector::ExactObjects(vec![id]);
    resolve(g, &Effect::Fight { attacker: one(a), defender: one(b) }, a, 1);
    g.battlefield_find(a).is_some_and(|c| c.damage > 0)
}
