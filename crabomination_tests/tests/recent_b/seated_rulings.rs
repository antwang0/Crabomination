//! Cards read against their own rulings, second round (seated, unfrozen cards).

use crabomination::card::{CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::TurnStep;
use crabomination::game::effects::EffectContext;

use super::cmdr_kit::*;

/// "Any number of additional upkeep steps after this phase": upkeeps alone, then the main phase.
#[test]
fn obekas_upkeeps_follow_combat() {
    let mut g = pod(2);
    let obeka = ready(&mut g, 0, catalog::obeka_splitter_of_seconds());
    assert!(attack(&mut g, obeka, 1));
    let mut seen = Vec::new();
    for _ in 0..60 {
        if g.step == TurnStep::End {
            break;
        }
        if seen.last() != Some(&(g.step, g.upkeep_steps_this_turn)) {
            seen.push((g.step, g.upkeep_steps_this_turn));
        }
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
    assert_eq!(seen.iter().filter(|(s, _)| *s == TurnStep::Upkeep).count(), 2, "{seen:?}");
    assert!(!seen.iter().any(|(s, _)| *s == TurnStep::Draw), "{seen:?}");
    assert_eq!(seen.last().unwrap().0, TurnStep::PostCombatMain);
}

/// CR 707.9d — "a 1/1" of a Tarmogoyf is a 1/1.
#[test]
fn a_copy_with_its_own_size_drops_the_formula() {
    let mut g = pod(2);
    let goyf = ready(&mut g, 1, catalog::tarmogoyf());
    bury(&mut g, 0, catalog::lightning_bolt());
    let kaya = ready(&mut g, 0, catalog::kaya_intangible_slayer());
    let minus = catalog::kaya_intangible_slayer().loyalty_abilities[2].effect.clone();
    let ctx = EffectContext { targets: vec![perm(goyf)], ..EffectContext::for_ability(kaya, 0, None) };
    script(&mut g, [yes()]);
    g.resolve_effect(&minus, &ctx).unwrap();
    let copy = tokens(&g, 0)[0];
    assert_eq!(pt(&g, copy), (1, 1));
    assert_eq!(g.computed_permanent(copy).unwrap().colors.iter().collect::<Vec<_>>(), [crabomination::mana::Color::White]);
}

/// Oko copies each other nonland permanent, not one of them.
#[test]
fn oko_copies_every_other_permanent() {
    let mut g = pod(2);
    let oko = ready(&mut g, 0, catalog::oko_the_ringleader());
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::sol_ring());
    let last = catalog::oko_the_ringleader().loyalty_abilities.last().unwrap().effect.clone();
    resolve(&mut g, &last, oko, 0);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Several Chains are cumulative: a discard for each, one draw.
#[test]
fn two_chains_discard_twice() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 1, catalog::chains_of_mephistopheles());
    }
    for _ in 0..3 {
        hand(&mut g, 0, catalog::grizzly_bears());
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    assert!(g.draw_one(0, &mut Vec::new()));
    assert_eq!((g.players[0].graveyard.len(), g.players[0].hand.len()), (2, 2));
}

/// Two Phials: an empty-handed draw is three cards.
#[test]
fn two_phials_draw_three() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::phial_of_galadriel());
    }
    for _ in 0..4 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    g.players[0].hand.clear();
    g.draw_one(0, &mut Vec::new());
    assert_eq!(g.players[0].hand.len(), 3);
}

/// Below 1 life already, Worship floors nothing.
#[test]
fn worship_below_one_life() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::worship());
    ready(&mut g, 0, catalog::platinum_angel());
    g.players[0].life = -3;
    cast(&mut g, catalog::lightning_bolt(), &[crabomination::game::types::Target::Player(0)]);
    assert_eq!(life(&g, 0), -6);
}

/// Every target on Zada: each copy takes all its targets to one other creature.
#[test]
fn every_target_on_the_one_creature() {
    let mut g = pod(2);
    let zada = ready(&mut g, 0, catalog::zada_hedron_grinder());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::seeds_of_strength(), &[perm(zada), perm(zada), perm(zada)]);
    assert_eq!((pt(&g, zada), pt(&g, bear)), ((6, 6), (5, 5)));
}

/// "The other card" of two with one name is the other card.
#[test]
fn spellweaver_helix_on_two_of_a_name() {
    let mut g = pod(2);
    let axes: Vec<_> = (0..2).map(|_| bury(&mut g, 0, catalog::divination())).collect();
    let helix = ready(&mut g, 0, catalog::spellweaver_helix());
    for id in axes {
        let i = g.players[0].graveyard.iter().position(|c| c.id == id).unwrap();
        let mut card = g.players[0].graveyard.remove(i);
        card.exiled_with = Some(helix);
        g.exile.push(card);
    }
    for _ in 0..6 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    g.players[0].hand.clear();
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(g.players[0].hand.len(), 4);
}

/// Bestowed, Boon Satyr gives +4/+2 and no flash.
#[test]
fn boon_satyrs_bonus_is_size_alone() {
    let bonus = catalog::boon_satyr().equipped_bonus.unwrap();
    assert!(!bonus.keywords.contains(&Keyword::Flash));
    assert!(catalog::boon_satyr().keywords.contains(&Keyword::Flash));
}

/// Living Lore's exiled card is chosen.
#[test]
fn living_lore_takes_the_big_one() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::lightning_bolt());
    let axe = bury(&mut g, 0, catalog::lava_axe());
    let lore = enters(&mut g, 0, catalog::living_lore());
    assert!(exiled(&g, axe));
    assert_eq!(pt(&g, lore), (5, 5));
}

/// "Your life total becomes" your starting one is a gain that triggers see.
#[test]
fn exquisite_archangels_reset_is_a_gain() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::exquisite_archangel());
    let mate = ready(&mut g, 0, catalog::ajanis_pridemate());
    g.players[0].life = 2;
    cast(&mut g, catalog::lightning_bolt(), &[crabomination::game::types::Target::Player(0)]);
    assert!(exiled(&g, angel));
    assert_eq!((life(&g, 0), count(&g, mate, CounterType::PlusOnePlusOne)), (20, 1));
}

/// Its only card type is artifact, whatever it copied.
#[test]
fn machine_gods_effigy_is_an_artifact_only() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::boon_satyr());
    let effigy = enters(&mut g, 0, catalog::machine_gods_effigy());
    let d = &g.battlefield_find(effigy).unwrap().definition;
    assert_eq!((d.name, &d.card_types[..]), ("Boon Satyr", &[CardType::Artifact][..]));
    assert!(d.subtypes.creature_types.is_empty());
}

/// CR 708.10 — a face-down creature stays a 2/2 under Mirrorweave.
#[test]
fn mirrorweave_and_a_face_down_creature() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let morph = ready(&mut g, 1, catalog::air_elemental());
    g.battlefield_find_mut(morph).unwrap().turn_face_down();
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::mirrorweave(), &[perm(giant)]);
    assert_eq!((pt(&g, morph), pt(&g, bear)), ((2, 2), (3, 3)));
}

/// Suncleanser's lock is on that creature, not the one that comes back.
#[test]
fn suncleansers_lock_ends_with_the_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let sun = ready(&mut g, 0, catalog::suncleanser());
    g.battlefield_find_mut(sun).unwrap().chosen_permanent = Some(bear);
    assert!(g.counters_locked_on(bear));
    let to = ZoneDest::Battlefield { controller: PlayerRef::Seat(1), tapped: false };
    let what = || Selector::ExactObjects(vec![bear]);
    resolve(&mut g, &Effect::Exile { what: what() }, sun, 0);
    resolve(&mut g, &Effect::Move { what: what(), to }, sun, 0);
    assert!(on_board(&g, bear) && !g.counters_locked_on(bear));
}

/// Two extra beginning phases, one after the other (Sphinx of the Second Sun).
#[test]
fn two_extra_beginning_phases() {
    let mut g = pod(2);
    g.active_player_idx = 0;
    g.step = TurnStep::PostCombatMain;
    let sphinx = ready(&mut g, 0, catalog::sphinx_of_the_second_sun());
    let one = Effect::AdditionalBeginningPhase { count: Value::ONE };
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    resolve(&mut g, &one, sphinx, 0);
    resolve(&mut g, &one, sphinx, 0);
    let had = g.upkeep_steps_this_turn;
    until(&mut g, 0, TurnStep::End);
    assert_eq!(g.upkeep_steps_this_turn, had + 2);
}

/// Two Cursed Wombats: a counter from each.
#[test]
fn two_wombats_two_counters() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::cursed_wombat());
    }
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let add = Effect::AddCounter { what: Selector::ExactObjects(vec![bear]), kind: CounterType::PlusOnePlusOne, amount: Value::ONE };
    resolve(&mut g, &add, bear, 0);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 3);
}

/// CR 614.5 — two Crafty Cutpurses, one a side: the token is taken and taken back.
#[test]
fn two_cutpurses_cancel() {
    let mut g = pod(2);
    for seat in 0..2 {
        g.players[seat].steals_opponent_tokens_this_turn = true;
    }
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let soldier = crabomination::card::TokenDefinition { name: "Soldier".into(), power: 1, toughness: 1, card_types: vec![CardType::Creature], ..Default::default() };
    let mint = Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: std::sync::Arc::new(soldier) };
    resolve(&mut g, &mint, bear, 0);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 0));
}

/// Mirror Mockery's token has no ability of its own, and goes at end of combat all the same.
#[test]
fn mirror_mockerys_token_is_a_plain_copy() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = ready(&mut g, 0, catalog::mirror_mockery());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, bear, 1));
    let copy = tokens(&g, 0)[0];
    assert!(g.battlefield_find(copy).unwrap().definition.triggered_abilities.is_empty());
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert!(!on_board(&g, copy));
}

/// Two free casts a turn off two of them.
#[test]
fn two_of_one_with_the_multiverse() {
    use crabomination::game::types::GameAction;
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::one_with_the_multiverse());
    }
    let free = |g: &mut crabomination::game::GameState| {
        let card_id = hand(g, 0, catalog::hill_giant());
        g.players[0].mana_pool = Default::default();
        g.priority.player_with_priority = 0;
        let cast = GameAction::CastSpellAlternative { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, pitch_card: None };
        let ok = g.perform_action(cast).is_ok();
        crabomination::game::drain_stack(g);
        ok
    };
    assert_eq!([free(&mut g), free(&mut g), free(&mut g)], [true, true, false]);
}
