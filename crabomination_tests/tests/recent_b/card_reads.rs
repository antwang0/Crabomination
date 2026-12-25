//! Cards read against their printed text at random (two-hundred-eighteenth): order of a resolution, "up to one",
//! one search or several, a condition left out.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog::{self, commander_text};
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::mana::Color;
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;


/// CR 608.2c — "Destroy target creature. Its controller …": what leaves doesn't see what its controller is given.
#[test]
fn cr_608_2c_a_removal_pays_after_it_removes() {
    for (spell, gain) in [
        (catalog::rapid_hybridization(), 0),
        (catalog::beast_within(), 0),
        (catalog::bovine_intervention(), 0),
        (catalog::crib_swap(), 0),
        (catalog::angelic_ascension(), 0),
        (catalog::last_breath(), 4),
    ] {
        let name = spell.name;
        // A frozen duel definition plays its printed text at a Commander table.
        let spell = commander_text(&spell).unwrap_or(spell);
        let mut g = edh(2);
        let warden = ready(&mut g, 1, catalog::soul_warden());
        let before = life(&g, 1);
        cast(&mut g, spell, &[perm(warden)]);
        assert!(!on_board(&g, warden), "{name}");
        assert_eq!(life(&g, 1), before + gain, "{name}");
        assert_eq!(tokens(&g, 1).len(), usize::from(gain == 0), "{name}");
    }
    // The toughness is read as it last was (CR 608.2h).
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::avenger_en_dal());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let before = life(&g, 1);
    g.attacking.clear();
    hand(&mut g, 0, catalog::forest());
    begin(&mut g, 1, TurnStep::DeclareAttackers);
    g.attacking.push(crabomination::game::types::Attack {
        attacker: wall,
        target: crabomination::game::types::AttackTarget::Player(0),
    });
    assert!(activate(&mut g, mage, 0, &[perm(wall)]));
    assert_eq!((life(&g, 1), exiled(&g, wall)), (before + 8, true));
}

/// Overload: a basic for each creature exiled, its controller's.
#[test]
fn winds_of_abandon_overloads() {
    let mut g = pod(3);
    let theirs = [(1, catalog::grizzly_bears()), (1, catalog::hill_giant()), (2, catalog::soul_warden())]
        .map(|(s, d)| ready(&mut g, s, d));
    for s in [1, 2] {
        (0..3).for_each(|_| {
            on_top(&mut g, s, catalog::forest());
        });
    }
    let before = life(&g, 2);
    let winds = hand(&mut g, 0, catalog::winds_of_abandon());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: winds, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(theirs.iter().all(|c| exiled(&g, *c)));
    let lands = |s: usize| g.battlefield.iter().filter(|c| c.controller == s && c.definition.is_land() && c.tapped).count();
    assert_eq!((lands(1), lands(2), life(&g, 2)), (2, 1, before));
}

/// "Search for up to three" is one search and one shuffle.
#[test]
fn buried_alive_searches_once() {
    let mut g = pod(2);
    let ids = [0; 4].map(|_| on_top(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, ids[..3].iter().map(|c| DecisionAnswer::Search(Some(*c))));
    let id = hand(&mut g, 0, catalog::buried_alive());
    flood(&mut g, 0);
    let mut events = g
        .perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap();
    events.extend(drain(&mut g));
    assert_eq!(shuffled(&events), 1);
    assert_eq!(ids.iter().filter(|c| in_graveyard(&g, 0, **c)).count(), 3);
}

fn drain(g: &mut GameState) -> Vec<crabomination::game::GameEvent> {
    let mut all = vec![];
    while !g.stack.is_empty() {
        all.extend(g.perform_action(GameAction::PassPriority).unwrap());
    }
    all
}

/// Landfall asks whether a land entered, not whether it is still here.
#[test]
fn tomb_hex_remembers_a_land_that_left() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::air_elemental());
    let land = enters(&mut g, 0, catalog::forest());
    destroy(&mut g, land);
    cast(&mut g, catalog::tomb_hex(), &[perm(giant)]);
    assert!(in_graveyard(&g, 1, giant));
}

/// CR 601.2c — with nothing to target, "up to one target" leaves the rest of the ability.
#[test]
fn cr_601_2c_up_to_one_target_over_an_empty_board() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::persistent_constrictor());
    upkeep(&mut g, 1);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 19);

    let mut g = pod(2);
    let lammasu = ready(&mut g, 0, catalog::absolving_lammasu());
    destroy(&mut g, lammasu);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 23);

    let mut g = pod(2);
    let elspeth = ready(&mut g, 0, catalog::elspeth_resplendent());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: elspeth, ability_index: 0, target: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, elspeth, CounterType::Loyalty), 6);
}

/// Void, or nothing.
#[test]
fn roving_actuator_needs_void() {
    for void in [false, true] {
        let mut g = pod(2);
        let bolt = bury(&mut g, 0, catalog::lightning_bolt());
        if void {
            let bear = ready(&mut g, 1, catalog::grizzly_bears());
            destroy(&mut g, bear);
            drain_stack(&mut g);
        }
        script(&mut g, [yes()]);
        enters(&mut g, 0, catalog::roving_actuator());
        drain_stack(&mut g);
        assert_eq!((life(&g, 1), exiled(&g, bolt)), if void { (17, true) } else { (20, false) });
    }
}

/// Flying, not a flying counter.
#[test]
fn valkyries_call_gives_no_flying_counter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::valkyries_call());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert!(has(&g, bear, Keyword::Flying));
    assert_eq!(pt(&g, bear), (3, 3));
    let c = g.battlefield_find(bear).unwrap();
    assert!(c.keyword_counters.is_empty());
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Angel));
}

/// CR 205.1b — until end of turn he is a creature and no planeswalker; his loyalty waits.
#[test]
fn cr_205_1b_sarkhan_is_no_planeswalker_while_a_dragon() {
    let mut g = pod(2);
    let sarkhan = ready(&mut g, 0, catalog::sarkhan_the_dragonspeaker());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: sarkhan, ability_index: 0, target: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    let cp = g.computed_permanent(sarkhan).unwrap();
    assert_eq!(cp.card_types().to_vec(), [crabomination::card::CardType::Creature]);
    assert_eq!((pt(&g, sarkhan), count(&g, sarkhan, CounterType::Loyalty)), ((4, 4), 5));
}

/// The permission covers a Zombie that dies later in the turn.
#[test]
fn liliana_untouched_by_death_reaches_a_later_zombie() {
    let mut g = pod(2);
    let lili = ready(&mut g, 0, catalog::liliana_untouched_by_death());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: lili, ability_index: 2, target: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    let zombie = ready(&mut g, 0, catalog::walking_corpse());
    cast(&mut g, catalog::lightning_bolt(), &[perm(zombie)]);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: zombie, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, zombie));
}

/// CR 701.23 — a seat that answers for itself makes one search too: one tax, one shuffle; declining ends it.
#[test]
fn cr_701_23_a_paused_search_goes_on_as_the_same_search() {
    use crabomination::decision::Decision;
    // Buried Alive, declined at once: nothing more is asked. Yasharn: a Forest and a Plains.
    for (spell, take, asks) in [
        (catalog::cultivate(), true, 2),
        (catalog::buried_alive(), false, 1),
        (catalog::yasharn_implacable_earth(), true, 2),
        // One onto the battlefield, the rest into hand; and declined halfway.
        (catalog::nissas_pilgrimage(), true, 2),
        (catalog::nissas_pilgrimage(), false, 2),
    ] {
        let name = spell.name;
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        let seen = [catalog::forest(), catalog::plains(), catalog::grizzly_bears(), catalog::forest()].map(|d| on_top(&mut g, 0, d));
        let id = hand(&mut g, 0, spell);
        flood(&mut g, 0);
        if name == "Cultivate" {
            ready(&mut g, 1, catalog::leonin_arbiter());
            g.players[0].mana_pool.empty();
            g.players[0].mana_pool.add(Color::Green, 1);
            g.players[0].mana_pool.add_colorless(4);
        }
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap();
        let (mut asked, mut shuffles) = (0, 0);
        loop {
            let action = match g.pending_decision.as_ref().map(|p| p.decision.clone()) {
                Some(Decision::SearchLibrary { candidates, .. }) => {
                    asked += 1;
                    let pick = candidates.iter().map(|c| c.0).find(|c| seen.contains(c)).filter(|_| take);
                    GameAction::SubmitDecision(DecisionAnswer::Search(pick))
                }
                Some(_) => GameAction::SubmitDecision(yes()),
                None if g.stack.is_empty() => break,
                None => GameAction::PassPriority,
            };
            shuffles += shuffled(&g.perform_action(action).unwrap());
        }
        assert_eq!((asked, shuffles), (asks, 1), "{name}");
        let got = seen.iter().filter(|c| !g.players[0].library.iter().any(|l| l.id == **c)).count();
        assert_eq!(got, if take { 2 } else { 0 }, "{name}");
    }
}

fn shuffled(events: &[crabomination::game::GameEvent]) -> usize {
    events.iter().filter(|e| matches!(e, crabomination::game::GameEvent::LibraryShuffled { .. })).count()
}

/// Goblin Recruiter: the library is shuffled, once, under the pile.
#[test]
fn goblin_recruiter_shuffles_under_the_pile() {
    let mut g = pod(2);
    let goblins = [0; 2].map(|_| g.add_card_to_library(0, catalog::goblin_piker()));
    script(&mut g, goblins.map(|c| DecisionAnswer::Search(Some(c))));
    let src = ready(&mut g, 0, catalog::goblin_recruiter());
    let search = catalog::goblin_recruiter().triggered_abilities[0].effect.clone();
    let events = g.resolve_effect(&search, &crabomination::game::effects::EffectContext::for_ability(src, 0, None)).unwrap();
    assert_eq!(shuffled(&events), 1);
    assert!(g.players[0].library[..2].iter().all(|c| goblins.contains(&c.id)));
}

/// "Sacrifice it. If you do": the land doesn't see the Levy leave after it.
#[test]
fn charitable_levy_leaves_first() {
    let mut g = pod(2);
    let levy = ready(&mut g, 0, catalog::charitable_levy());
    let plains = on_top(&mut g, 0, catalog::plains());
    on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(plains))]);
    let held = cards(&g, 0);
    for _ in 0..3 {
        cast(&mut g, catalog::dark_ritual(), &[]);
    }
    assert!(in_graveyard(&g, 0, levy) && tapped(&g, plains));
    assert_eq!(cards(&g, 0), held + 1);
}

/// "Create two" is one creation: what looks once at the batch sees both.
#[test]
fn doctor_doom_makes_two_at_once() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::doctor_doom());
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Every creature dealt damage can't block, a sixth as well.
#[test]
fn huatli_stops_each_creature_she_hits() {
    let mut g = pod(2);
    let huatli = ready(&mut g, 0, catalog::huatli_warrior_poet());
    g.battlefield_find_mut(huatli).unwrap().add_counters(CounterType::Loyalty, 4);
    let walls = [0; 6].map(|_| ready(&mut g, 1, catalog::wall_of_stone()));
    let spared = ready(&mut g, 1, catalog::wall_of_stone());
    let minus_x = catalog::huatli_warrior_poet().loyalty_abilities[2].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(huatli, 0, None);
    ctx.targets = walls.iter().map(|w| perm(*w)).collect();
    ctx.x_value = 6;
    g.resolve_effect(&minus_x, &ctx).unwrap();
    assert!(walls.iter().all(|w| has(&g, *w, Keyword::CantBlock)));
    assert!(!has(&g, spared, Keyword::CantBlock));
}

/// CR 204.2 — a turned-over card is its indicator's colour: Pyroblast's "if it's blue" sees the Aberration.
#[test]
fn cr_204_2_a_back_face_is_coloured() {
    use crabomination::card::CardDefinition;
    use crabomination::mana::Color::*;
    let table = |d: CardDefinition| commander_text(&d).unwrap_or(d);
    for (def, colors) in [
        (table(catalog::delver_of_secrets()), vec![Blue]),
        (catalog::brigid_clachans_heart(), vec![Green]),
        (catalog::lantern_bearer(), vec![Blue]),
        (catalog::kefka_court_mage(), vec![Blue, Black, Red]),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let id = ready(&mut g, 0, def.back_face.as_deref().unwrap().clone());
        assert_eq!(g.computed_permanent(id).unwrap().colors.iter().collect::<Vec<_>>(), colors, "{name}");
    }
}
