//! One event by every way to it: an Aura becomes attached.

use crabomination::card::{EnchantmentSubtype, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::{GameState, drain_stack};
use crabomination::game::types::GameAction;

use super::judge_kit::*;

/// CR 303.4, 702.103b: "whenever an Aura you control becomes attached to a creature you control": cast, bestowed, put into play by an
/// effect, a Role, or moved from one creature to the next.
#[test]
fn cr_303_4_a_siona_and_every_way_to_attach() {
    for how in ["cast", "bestowed", "returned", "a role", "moved", "an opponent's creature"] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let old = ready(&mut g, 0, catalog::holy_strength());
        g.battlefield_find_mut(old).unwrap().attached_to = Some(bear);
        let theirs = ready(&mut g, 1, catalog::hill_giant());
        ready(&mut g, 0, catalog::siona_captain_of_the_pyleas());
        match how {
            "cast" => {
                cast(&mut g, catalog::rancor(), &[perm(bear)]);
            }
            "bestowed" => {
                let satyr = hand(&mut g, 0, catalog::boon_satyr());
                flood(&mut g, 0);
                let bestow = GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
                g.perform_action(bestow).unwrap();
                drain_stack(&mut g);
            }
            "returned" => {
                let aura = bury(&mut g, 0, catalog::rancor());
                script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
                cast(&mut g, catalog::replenish(), &[]);
                assert!(on_board(&g, aura), "{}", asked(&g));
            }
            "a role" => {
                cast(&mut g, catalog::become_brutes(), &[perm(bear)]);
            }
            "moved" => {
                let wolf = ready(&mut g, 0, catalog::craw_wurm());
                let shift = Effect::Attach { what: Selector::This, to: Selector::ExactObjects(vec![wolf]) };
                resolve(&mut g, &shift, old, 0);
                assert_eq!(g.battlefield_find(old).unwrap().attached_to, Some(wolf));
            }
            _ => {
                cast(&mut g, catalog::pacifism(), &[perm(theirs)]);
            }
        }
        let soldiers = of_name(&g, "Human Soldier").len();
        assert_eq!(soldiers, usize::from(how != "an opponent's creature"), "{how}");
    }
}

/// "When this Equipment becomes attached to a creature": equipped, or put on it by an effect.
#[test]
fn cr_301_5_gear_that_hears_itself_attached() {
    for equipped in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let axe = ready(&mut g, 0, catalog::enormous_energy_blade());
        if equipped {
            assert!(equip(&mut g, axe, bear));
        } else {
            resolve(&mut g, &Effect::Attach { what: Selector::This, to: Selector::ExactObjects(vec![bear]) }, axe, 0);
        }
        assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(bear));
        assert!(tapped(&g, bear), "equipped {equipped}");
    }
}

/// CR 702.103b: a bestowed creature is an Aura while it is attached, to whatever counts or moves Auras.
#[test]
fn cr_702_103_a_bestowed_aura_counts() {
    let mut g = pod(2);
    let dancer = ready(&mut g, 0, catalog::kor_spiritdancer());
    let satyr = hand(&mut g, 0, catalog::boon_satyr());
    flood(&mut g, 0);
    let bestow = GameAction::CastBestow { card_id: satyr, target: Some(perm(dancer)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(bestow).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, dancer), (6, 6), "0/2, an Aura, and its +4/+2");
    let aura = R::HasEnchantmentSubtype(EnchantmentSubtype::Aura);
    let was = life(&g, 0);
    resolve(&mut g, &Effect::GainLife { who: Selector::You, amount: Value::count(Selector::EachPermanent(aura)) }, dancer, 0);
    assert_eq!(life(&g, 0) - was, 1, "for each Aura");
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    cast(&mut g, catalog::fumble(), &[perm(dancer)]);
    assert_eq!(pt(&g, bear), (6, 4), "{}", asked(&g));
}

/// CR 303.4: "enchanted" is an Aura on it: under an Enchanted Evening a Bonesplitter is an enchantment, and no Aura.
#[test]
fn cr_303_4_an_equipped_creature_is_not_enchanted() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, axe, bear));
    ready(&mut g, 0, catalog::enchanted_evening());
    let enchanted = |g: &GameState| g.evaluate_requirement_static(&R::IsEnchanted, &perm(bear), 0, None);
    assert!(!enchanted(&g));
    cast(&mut g, catalog::rancor(), &[perm(bear)]);
    assert!(enchanted(&g));
}
