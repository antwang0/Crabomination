//! "Destroy it. Its controller …": what goes is gone before the rest happens, and the rest knows what it was.

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::effect::Effect;
use crabomination::game::GameState;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::Target;

use super::judge_kit::*;

type Card = fn() -> CardDefinition;

/// An ability of `source`, resolved at `target`.
fn aimed(g: &mut GameState, effect: &Effect, source: CardId, target: CardId) {
    let ev = g.resolve_effect(effect, &EffectContext::for_ability(source, 0, Some(perm(target)))).unwrap();
    g.dispatch_triggers_for_events(&ev);
    settle(g);
}

/// Seat 0's `def` enters and its first trigger is aimed at `target`.
fn etb_at(g: &mut GameState, def: CardDefinition, target: CardId) {
    let def = now(def);
    let effect = def.triggered_abilities[0].effect.clone();
    let id = ready(g, 0, def);
    aimed(g, &effect, id, target);
}

/// CR 608.2c — a Soul Warden is gone before what replaces her enters.
#[test]
fn cr_608_2c_the_removed_one_never_sees_what_it_left() {
    for (name, spell, x, leaves) in [
        ("Hour of Need", catalog::hour_of_need as Card, None, Some("Sphinx")),
        ("Curse of the Swine", catalog::curse_of_the_swine, Some(1), Some("Boar")),
        ("Unexplained Absence", catalog::unexplained_absence, None, None),
    ] {
        let mut g = pod(2);
        let warden = ready(&mut g, 1, catalog::soul_warden());
        let was = (life(&g, 1), g.battlefield.len());
        announce_x(&mut g, 0, spell(), &[perm(warden)], x);
        settle(&mut g);
        assert!(exiled(&g, warden), "{name}");
        assert_eq!((life(&g, 1), g.battlefield.len()), was, "{name}");
        assert!(leaves.is_none_or(|t| named(&g, t) == 1), "{name}");
    }
}

/// "If it was …" is asked of the permanent as it last was.
#[test]
fn cr_608_2h_what_it_was_is_known_after_it_left() {
    // Tapped, for Brackish Blunder's Map.
    for was in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().tapped = was;
        cast(&mut g, catalog::brackish_blunder(), &[perm(bear)]);
        assert_eq!((in_hand(&g, 1, bear), named(&g, "Map")), (true, was as usize));
        // Damaged, for Faller's Faithful.
        let bear = ready(&mut g, 1, catalog::craw_wurm());
        if was {
            cast(&mut g, catalog::shock(), &[perm(bear)]);
        }
        let had = cards(&g, 1);
        etb_at(&mut g, catalog::fallers_faithful(), bear);
        assert!(in_graveyard(&g, 1, bear));
        assert_eq!(cards(&g, 1) - had, if was { 0 } else { 2 });
        // A token, for Sunpearl Kirin.
        let mut t = catalog::grizzly_bears();
        t.name = "Cub";
        let cub = ready(&mut g, 0, t);
        g.battlefield_find_mut(cub).unwrap().is_token = was;
        let had = cards(&g, 0);
        etb_at(&mut g, catalog::sunpearl_kirin(), cub);
        assert!(!on_board(&g, cub));
        assert_eq!(cards(&g, 0) - had, 1);
        assert_eq!(in_hand(&g, 0, cub), !was);
        // Yours, for Boomerang Basics.
        let bear = ready(&mut g, !was as usize, catalog::grizzly_bears());
        let had = cards(&g, 0);
        cast(&mut g, catalog::boomerang_basics(), &[perm(bear)]);
        assert_eq!(cards(&g, 0) - had, if was { 2 } else { 0 });
    }
}

/// The same, of an attacker (Prophesied End, Desculpting Blast).
#[test]
fn an_attacker_was_attacking() {
    for attacks in [true, false] {
        for (spell, seen) in [(catalog::prophesied_end as Card, !attacks), (catalog::desculpting_blast, attacks)] {
            let mut g = pod(2);
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            if attacks {
                assert!(attack(&mut g, bear, 1));
            }
            let had = cards(&g, 0) + named(&g, "Drone");
            cast(&mut g, spell(), &[perm(bear)]);
            assert!(!on_board(&g, bear));
            let back = in_hand(&g, 0, bear) as usize;
            assert_eq!(cards(&g, 0) + named(&g, "Drone") - had - back, seen as usize);
        }
    }
}

/// Amounts are the last-known ones.
#[test]
fn how_much_it_was() {
    let mut g = pod(2);
    let mut at = |spell: Card, seat: usize, what: Card| {
        let id = ready(&mut g, seat, what());
        let was = [life(&g, 0), life(&g, 1)];
        cast(&mut g, spell(), &[perm(id)]);
        assert!(!on_board(&g, id), "{}", spell().name);
        [life(&g, 0) - was[0], life(&g, 1) - was[1]]
    };
    assert_eq!(at(catalog::vraskas_stoneglare, 1, catalog::craw_wurm), [4, 0]);
    assert_eq!(at(catalog::structural_distortion, 1, catalog::sol_ring), [0, -2]);
    assert_eq!(at(catalog::thermokarst, 1, catalog::snow_covered_forest), [1, 0]);
    assert_eq!(at(catalog::thermokarst, 1, catalog::forest), [0, 0]);
    assert_eq!(at(catalog::lilianas_defeat, 1, catalog::liliana_death_mage), [0, -3]);
    assert_eq!(at(catalog::oust, 1, catalog::craw_wurm), [0, 3]);

    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 2);
    let (had, was) = (cards(&g, 0), life(&g, 0));
    cast(&mut g, catalog::parting_thoughts(), &[perm(bear)]);
    assert_eq!((cards(&g, 0) - had, was - life(&g, 0)), (2, 2));

    let warp = ready(&mut g, 1, catalog::enchanted_evening());
    cast(&mut g, catalog::aura_mutation(), &[perm(warp)]);
    assert_eq!(named(&g, "Saproling"), 5);

    let mage = walker(&mut g, 0, catalog::liliana_death_mage(), 6);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let was = life(&g, 1);
    assert!(loyalty(&mut g, mage, 1, Some(perm(bear))));
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(was - life(&g, 1), 2);
}

/// Unforge burns the creature the Equipment was on; Gloomwidow's Feast asks the color of what it ate.
#[test]
fn whom_it_was_on_and_what_color() {
    let mut g = pod(2);
    let (wurm, axe) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::bonesplitter()));
    assert!(equip(&mut g, axe, wurm));
    cast(&mut g, catalog::unforge(), &[perm(axe)]);
    assert!(in_graveyard(&g, 0, axe));
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 2);
    for (flyer, spiders) in [(catalog::serra_angel as Card, 0), (catalog::air_elemental, 1)] {
        let id = ready(&mut g, 1, flyer());
        cast(&mut g, catalog::gloomwidows_feast(), &[perm(id)]);
        assert!(in_graveyard(&g, 1, id));
        assert_eq!(named(&g, "Spider"), spiders);
    }
}

/// Cards from a graveyard: moved first, then counted, copied or read.
#[test]
fn a_card_that_left_the_graveyard_is_still_read() {
    let buried = |g: &mut GameState, c: Card| bury(g, 0, c());
    let mut g = pod(2);
    for (spell, gain) in [(catalog::healing_technique as Card, 6), (catalog::cemetery_recruitment, 0)] {
        let id = buried(&mut g, catalog::craw_wurm);
        let was = (life(&g, 0), cards(&g, 0));
        cast(&mut g, spell(), &[perm(id)]);
        assert!(in_hand(&g, 0, id));
        assert_eq!((life(&g, 0) - was.0, cards(&g, 0) - was.1), (gain, 1), "{}", spell().name);
    }
    let zombie = buried(&mut g, catalog::gravecrawler);
    let had = cards(&g, 0);
    cast(&mut g, catalog::cemetery_recruitment(), &[perm(zombie)]);
    assert_eq!(cards(&g, 0) - had, 2);

    let wurm = buried(&mut g, catalog::craw_wurm);
    cast(&mut g, catalog::scour_the_desert(), &[perm(wurm)]);
    assert_eq!((exiled(&g, wurm), named(&g, "Bird")), (true, 4));

    let relic = buried(&mut g, catalog::sol_ring);
    let was = life(&g, 0);
    etb_at(&mut g, catalog::razor_hippogriff(), relic);
    assert_eq!((in_hand(&g, 0, relic), life(&g, 0) - was), (true, 1));

    let elf = ready(&mut g, 0, catalog::craw_wurm());
    let was = life(&g, 0);
    etb_at(&mut g, catalog::niambi_esteemed_speaker(), elf);
    assert_eq!((in_hand(&g, 0, elf), life(&g, 0) - was), (true, 6));

    let bolt = buried(&mut g, catalog::cancel);
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::volcanic_vision(), &[perm(bolt)]);
    assert!(in_hand(&g, 0, bolt));
    assert_eq!(g.battlefield_find(theirs).unwrap().damage, 3);
}

/// CR 707.2 — a copy of the card exiled for it.
#[test]
fn a_copy_of_the_card_just_exiled() {
    for (name, spell, x) in [("Hour of Eternity", catalog::hour_of_eternity as Card, Some(1))] {
        let mut g = pod(2);
        let wurm = bury(&mut g, 0, catalog::craw_wurm());
        announce_x(&mut g, 0, spell(), &[perm(wurm)], x);
        settle(&mut g);
        assert!(exiled(&g, wurm), "{name}");
        assert_eq!(pt(&g, of_name(&g, "Craw Wurm")[0]), (4, 4), "{name}");
    }
    // A trigger's, an ability's, a planeswalker's.
    for (def, effect) in [
        (catalog::sauron_the_necromancer(), catalog::sauron_the_necromancer().triggered_abilities[0].effect.clone()),
        (catalog::blastoneuron(), catalog::blastoneuron().triggered_abilities[0].effect.clone()),
        (catalog::lazotep_quarry(), catalog::lazotep_quarry().activated_abilities[2].effect.clone()),
        (catalog::nahiri_the_unforgiving(), catalog::nahiri_the_unforgiving().loyalty_abilities[2].effect.clone()),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let source = ready(&mut g, 0, def);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        aimed(&mut g, &effect, source, bear);
        assert!(exiled(&g, bear), "{name}");
        assert_eq!(named(&g, "Grizzly Bears"), 1, "{name}");
    }
}

/// Kaya's −3 and Kinzu copy what they exile; Selfless Exorcist is hit by the card; the Slagwurm gains the toughness.
#[test]
fn exiled_and_copied_or_fought() {
    let mut g = pod(2);
    let kaya = walker(&mut g, 0, catalog::kaya_intangible_slayer(), 6);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(loyalty(&mut g, kaya, 2, Some(perm(wurm))));
    assert!(exiled(&g, wurm));
    assert_eq!(pt(&g, of_name(&g, "Craw Wurm")[0]), (1, 1));

    ready(&mut g, 0, catalog::kinzu_of_the_bleak_coven());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    assert_eq!(pt(&g, of_name(&g, "Grizzly Bears")[0]), (1, 1));

    let priest = ready(&mut g, 0, catalog::selfless_exorcist());
    let dead = bury(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, priest, 0, &[perm(dead)]));
    assert!(exiled(&g, dead));
    assert_eq!(g.battlefield_find(priest).unwrap().damage, 2);

    let mut g = pod(2);
    let slag = ready(&mut g, 0, catalog::engulfing_slagwurm());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let was = life(&g, 0);
    assert!(attack(&mut g, slag, 1) && block(&mut g, &[(wurm, slag)]));
    assert!(in_graveyard(&g, 1, wurm));
    assert_eq!(life(&g, 0) - was, 4);
}

/// Whose it was: Sofia's Junk, the Frogs' card, Magmatic Hellkite's land, Orcish Mine's 2 damage.
#[test]
fn whose_it_was() {
    let mut g = pod(2);
    let kaya = ready(&mut g, 1, catalog::isamaru_hound_of_konda());
    etb_at(&mut g, catalog::commander_sofia_daguerre(), kaya);
    assert!(in_graveyard(&g, 1, kaya));
    assert_eq!(tokens(&g, 1).len(), 1);

    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let had = cards(&g, 1);
    let frogs = ready(&mut g, 0, catalog::king_solomons_frogs());
    let Effect::If { then, .. } = &catalog::king_solomons_frogs().triggered_abilities[0].effect else {
        aimed(&mut g, &catalog::king_solomons_frogs().triggered_abilities[0].effect.clone(), frogs, wurm);
        assert_eq!((exiled(&g, wurm), cards(&g, 1) - had), (true, 1));
        return;
    };
    aimed(&mut g, then, frogs, wurm);
    assert_eq!((exiled(&g, wurm), cards(&g, 1) - had), (true, 1));

    let mine = ready(&mut g, 1, catalog::tolarian_academy());
    etb_at(&mut g, catalog::magmatic_hellkite(), mine);
    assert!(in_graveyard(&g, 1, mine));
    let island = of_name(&g, "Island")[0];
    assert!(tapped(&g, island) && g.battlefield_find(island).unwrap().controller == 1);
}

/// "When you airbend" and "one or more permanents phase out" hear one event of several.
#[test]
fn cr_603_2c_several_at_once_exiled_until() {
    let mut g = pod(4);
    let watchers = [1, 2, 3].map(|p| ready(&mut g, p, catalog::craw_wurm()));
    let doctor = ready(&mut g, 0, catalog::the_war_doctor());
    let count = |g: &GameState| g.battlefield_find(doctor).unwrap().counter_count(crabomination::card::CounterType::Time);
    let targets: Vec<Target> = watchers.map(perm).to_vec();
    for effect in [
        catalog::grasp_of_fate().triggered_abilities[0].effect.clone(),
        catalog::haytham_kenway().triggered_abilities[0].effect.clone(),
    ] {
        let grasp = ready(&mut g, 0, catalog::grasp_of_fate());
        let had = count(&g);
        let mut ctx = EffectContext::for_ability(grasp, 0, None);
        ctx.targets = targets.clone();
        let ev = g.resolve_effect(&effect, &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
        settle(&mut g);
        assert!(watchers.iter().all(|&id| exiled(&g, id)));
        assert_eq!(count(&g) - had, 1);
        destroy(&mut g, grasp);
        assert!(watchers.iter().all(|&id| on_board(&g, id)));
    }
}
