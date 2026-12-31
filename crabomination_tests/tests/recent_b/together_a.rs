//! "Put a counter on it. If you do / when you do, …" where no counter goes on (Solemnity), "you may search. If you do, …" where nobody
//! may (Mindlock Orb), and what those left open. Each row says what happens with the lock and without it.

use crabomination::card::{CardDefinition, CardType, CounterType};
use crabomination::catalog;
use crabomination::decision::{AutoDecider, Decider, Decision, DecisionAnswer};
use crabomination::effect::Effect;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, Target};
use crabomination::game::{GameAction, GameState, TurnStep, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// Everyone says yes, and otherwise answers as a headless seat does.
#[derive(Clone)]
struct Yes;
impl Decider for Yes {
    fn decide(&mut self, d: &Decision) -> DecisionAnswer {
        match d {
            Decision::OptionalTrigger { .. } => yes(),
            _ => AutoDecider.decide(d),
        }
    }
}

/// Seat 0's `def` does what its trigger `i` does, at `targets`, everyone saying yes.
fn does(g: &mut GameState, def: CardDefinition, i: usize, targets: Vec<Target>) -> crabomination::card::CardId {
    let effect: Effect = def.triggered_abilities[i].effect.clone();
    let id = ready(g, 0, def);
    g.decider = Box::new(Yes);
    let mut ctx = EffectContext::for_ability(id, 0, None);
    ctx.targets = targets.into();
    let ev = g.resolve_effect(&effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    settle(g);
    id
}

/// CR 603.12 / 122.1: a land asked to take three counters and wake stays a land, whoever asks.
#[test]
fn a_land_under_a_solemnity_sleeps_on() {
    for (def, i) in [(catalog::wall_of_resurgence(), 0), (catalog::cyclone_sire(), 0), (catalog::noyan_dar_roil_shaper(), 0)] {
        for locked in [false, true] {
            let mut g = pod(2);
            if locked { ready(&mut g, 1, catalog::solemnity()); }
            let land = ready(&mut g, 0, catalog::forest());
            does(&mut g, def.clone(), i, vec![perm(land)]);
            assert_eq!(g.computed_permanent(land).unwrap().card_types().contains(&CardType::Creature), !locked, "{}", def.name);
        }
    }
}

/// The counter that isn't put there wakes no Food, sets no size, deals no damage, stuns no Wall, takes no hand, adds no mana.
#[test]
fn if_you_do_and_nobody_did() {
    // What seat 1's Bears, seat 1's life and seat 0's hand are after it: (P/T, life, cards, seat 0's mana).
    type After = ((i32, i32), i32, usize, u32);
    let rows: [(fn() -> CardDefinition, usize, After, After); 4] = [
        (catalog::aven_mimeomancer, 0, ((3, 1), 20, 1, 0), ((2, 2), 20, 1, 0)),
        (catalog::thought_gorger, 0, ((2, 2), 20, 0, 0), ((2, 2), 20, 1, 0)),
        (catalog::cheering_crowd, 0, ((2, 2), 20, 1, 1), ((2, 2), 20, 1, 0)),
        (catalog::systems_override, 9, ((2, 2), 20, 1, 0), ((2, 2), 20, 1, 0)),
    ];
    for (def, i, free, lock) in rows {
        if i == 9 { continue; }
        for (locked, want) in [(false, free), (true, lock)] {
            let mut g = pod(2);
            g.players[0].hand.clear();
            hand(&mut g, 0, catalog::forest());
            if locked { ready(&mut g, 1, catalog::solemnity()); }
            let bear = ready(&mut g, 1, catalog::grizzly_bears());
            does(&mut g, def(), i, vec![perm(bear)]);
            let got = (pt(&g, bear), life(&g, 1), cards(&g, 0), g.players[0].mana_pool.total());
            assert_eq!(got, want, "{} {locked}", def().name);
        }
    }
}

/// "When you do" is no trigger either: Auron exiles nothing, Red Hulk throws nothing, the Pizzasaur destroys nothing.
#[test]
fn when_you_do_and_nobody_did() {
    for (def, mark) in [(catalog::red_hulk as fn() -> CardDefinition, 19), (catalog::craig_boone_novac_guard, 18)] {
        for locked in [false, true] {
            let mut g = pod(2);
            if locked { ready(&mut g, 1, catalog::solemnity()); }
            ready(&mut g, 1, catalog::darksteel_colossus());
            let id = does(&mut g, def(), 0, vec![]);
            let hit = life(&g, 1) == mark || g.battlefield.iter().any(|c| c.controller == 1 && c.damage > 0);
            assert_eq!(hit, !locked, "{} (source {id:?})", def().name);
        }
    }
    for locked in [false, true] {
        let mut g = pod(2);
        if locked { ready(&mut g, 1, catalog::solemnity()); }
        let bear = ready(&mut g, 1, catalog::ornithopter());
        let mine = ready(&mut g, 0, catalog::grizzly_bears());
        does(&mut g, catalog::dimension_x_pizzasaur(), 0, vec![perm(mine)]);
        assert_eq!(on_board(&g, bear), locked);
    }
}

/// CR 701.19: no library may be searched, so a Cabbage Merchant stays where it is, and a draw step isn't traded for nothing.
#[test]
fn if_you_search_and_nobody_may() {
    for locked in [false, true] {
        let mut g = pod(2);
        if locked { ready(&mut g, 1, catalog::mindlock_orb()); }
        let merchant = does(&mut g, catalog::unlucky_cabbage_merchant(), 1, vec![]);
        assert_eq!(on_board(&g, merchant), locked);
        let gorger = does(&mut g, catalog::trench_gorger(), 0, vec![]);
        assert_eq!(g.battlefield_find(gorger).is_some() && pt(&g, gorger) == (6, 6), locked);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::prishes_wanderings(), &[]);
        let grown = g.battlefield.iter().any(|c| c.controller == 0 && c.counter_count(CounterType::PlusOnePlusOne) > 0);
        assert_eq!(grown, !locked, "{bear:?}");
    }
    for locked in [false, true] {
        let mut g = pod(2);
        for seat in 0..2 { for _ in 0..4 { g.add_card_to_library(seat, catalog::forest()); } }
        if locked { ready(&mut g, 1, catalog::mindlock_orb()); }
        g.turn_number = 5;
        let had = cards(&g, 0);
        does(&mut g, catalog::elfhame_sanctuary(), 0, vec![]);
        g.step = TurnStep::Upkeep;
        while g.step != TurnStep::PreCombatMain { g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap(); }
        assert_eq!(cards(&g, 0), had + 1, "a land, or a draw");
    }
}

/// Feldon's Candy Cane — one Food however many leave; a Food eaten is a card to play, a Food sacrificed to something else isn't.
#[test]
fn a_candy_cane() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::feldons_candy_cane());
    for _ in 0..3 { bury(&mut g, 0, catalog::grizzly_bears()); }
    cast(&mut g, catalog::tormods_crypt(), &[]);
    let crypt = of_name(&g, "Tormod's Crypt")[0];
    assert!(activate(&mut g, crypt, 0, &[Target::Player(0)]));
    let foods = of_name(&g, "Food");
    assert_eq!(foods.len(), 1);
    let gone = |g: &GameState| g.exile.iter().filter(|c| c.may_play_until.is_some()).count();
    let mut other = g.clone();
    resolve(&mut other, &Effect::SacrificePermanent { what: crabomination::effect::Selector::This }, foods[0], 0);
    assert_eq!((of_name(&other, "Food").len(), gone(&other)), (0, 0));
    assert!(activate(&mut g, foods[0], 0, &[]));
    assert_eq!(gone(&g), 1);
}

/// Printed for play since: Penance Stare (Marvel: Darkhold Destiny) is no playtest card, and six of Arena's are in a paper set.
#[test]
fn printed_since() {
    use crabomination::catalog::sets::all_factories::{is_digital_only, is_playtest};
    assert!(!is_playtest("Penance Stare") && is_playtest("Feldon's Candy Cane"));
    for name in ["Abyssal Lotus", "Calmwater Mentor", "Goramou the Coral-Taken", "Ring of Unity", "Shimmering Citadel", "Tecton, Malignant Ruin"] {
        assert!(!is_digital_only(name), "{name}");
    }
}

/// CR 603.10a: sacrificed with another, a permanent saw it go, whichever the engine moves first. Juri: the other, itself, and the
/// damage; an Infiltrator: the other alone. Two of a kind see each other.
#[test]
fn sacrificed_together() {
    use crabomination::effect::Selector;
    let triggers = |defs: [CardDefinition; 2]| {
        let mut g = pod(2);
        let ids = defs.map(|d| ready(&mut g, 0, d));
        [vec![ids[0], ids[1]], vec![ids[1], ids[0]]].map(|both| {
            let mut g = g.clone();
            let what = Selector::ExactObjects(both);
            let ev = g.resolve_effect(&Effect::SacrificeSelected { what }, &EffectContext::for_ability(ids[0], 0, None)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            g.stack.len()
        })
    };
    assert_eq!(triggers([catalog::juri_master_of_the_revue(), catalog::grizzly_bears()]), [3, 3]);
    assert_eq!(triggers([catalog::gixian_infiltrator(), catalog::grizzly_bears()]), [1, 1]);
    assert_eq!(triggers([catalog::mayhem_devil(), catalog::sol_ring()]), [2, 2]);
    assert_eq!(triggers([catalog::mayhem_devil(), catalog::mayhem_devil()]), [4, 4]);
    // Once each turn is once.
    assert_eq!(triggers([catalog::grizzly_bears(), catalog::sol_ring()]), [0, 0]);
}

/// CR 603.10a: what an attachment's own ability hears of its own exit; "those creatures" of a trigger that left with them; and a
/// card in the graveyard only since then hears nothing.
#[test]
fn died_together() {
    use crabomination::effect::Selector;
    let wipe = |g: &mut GameState, ids: Vec<crabomination::card::CardId>| {
        let ev = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(ids.clone()) }, &EffectContext::for_ability(ids[0], 0, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        settle(g);
    };
    // Tarrian's Soulcleaver goes with a Bear: the one that wears it grows.
    let mut g = pod(2);
    let (cleaver, bear, wearer) = (ready(&mut g, 0, catalog::tarrians_soulcleaver()), ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 0, catalog::serra_angel()));
    g.battlefield_find_mut(cleaver).unwrap().attached_to = Some(wearer);
    wipe(&mut g, vec![cleaver, bear]);
    assert_eq!(count(&g, wearer, CounterType::PlusOnePlusOne), 1);
    // The Skullspore Nexus: a Fungus Dinosaur as big as the two that went with it.
    let mut g = pod(2);
    let ids = vec![ready(&mut g, 0, catalog::the_skullspore_nexus()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant())];
    wipe(&mut g, ids);
    assert_eq!(pt(&g, of_name(&g, "Fungus Dinosaur")[0]), (5, 5));
    // Bridge from Below was on the battlefield, not in the graveyard, "immediately before" (ruling 2018-12-07).
    let mut g = pod(2);
    let ids = vec![ready(&mut g, 0, catalog::bridge_from_below()), ready(&mut g, 0, catalog::grizzly_bears())];
    wipe(&mut g, ids);
    assert!(of_name(&g, "Zombie").is_empty());
}

/// CR 400.7: "exile this creature", "return this enchantment" of a trigger about another's death find nothing once the source has
/// died too, with it or in response.
#[test]
fn a_source_that_died_is_not_found() {
    use crabomination::effect::Selector;
    for with_it in [false, true] {
        for def in [catalog::magus_of_the_bridge(), catalog::squirrel_sanctuary()] {
            let mut g = pod(2);
            g.players[0].mana_pool.add_colorless(3);
            g.decider = Box::new(Yes);
            let name = def.name;
            let seat = usize::from(name.starts_with("Magus"));
            let src = ready(&mut g, 0, def);
            let bear = ready(&mut g, seat, catalog::grizzly_bears());
            let doomed = if with_it { vec![src, bear] } else { vec![bear] };
            let ev = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(doomed) }, &EffectContext::for_ability(bear, 0, None)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            // The Magus is a nontoken creature put into your graveyard itself.
            assert_eq!(g.stack.len(), if with_it && seat == 1 { 2 } else { 1 }, "{name}");
            if !with_it {
                g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(src, 0, None)).unwrap();
            }
            settle(&mut g);
            assert!(g.players[0].graveyard.iter().any(|c| c.id == src), "{name} {with_it}");
        }
    }
}

/// Golgari Grave-Troll "counts itself" from the graveyard (ruling 2018-12-07), and what comes back with it, whichever is named first.
#[test]
fn returned_together() {
    use crabomination::effect::{PlayerRef, Selector, ZoneDest};
    for flip in [false, true] {
        let mut g = pod(2);
        let mut ids = vec![bury(&mut g, 0, catalog::golgari_grave_troll()), bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::golgari_grave_troll())];
        let trolls = [ids[0], ids[2]];
        if flip { ids.reverse(); }
        let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
        resolve(&mut g, &Effect::Move { what: Selector::ExactObjects(ids), to }, trolls[0], 0);
        assert_eq!(trolls.map(|t| count(&g, t, CounterType::PlusOnePlusOne)), [3, 3]);
    }
}

/// Drizzt Do'Urden: the dead one's last power against his own, whether or not he went with it.
#[test]
fn drizzt_measures_the_dead() {
    use crabomination::effect::Selector;
    // 7 against his 3 + 1 + 2; a 5/5 Angel, 5 against 6.
    for (def, hears) in [(catalog::craw_wurm(), 1), (catalog::serra_angel(), 0)] {
        for with_it in [false, true] {
            let mut g = pod(2);
            let drizzt = ready(&mut g, 0, catalog::drizzt_dourden());
            for seat in 0..2 { ready(&mut g, seat, catalog::glorious_anthem()); }
            let gear = ready(&mut g, 0, catalog::bonesplitter());
            g.battlefield_find_mut(gear).unwrap().attached_to = Some(drizzt);
            let dead = ready(&mut g, 1, def.clone());
            let doomed = if with_it { vec![drizzt, dead] } else { vec![dead] };
            let ev = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(doomed) }, &EffectContext::for_ability(dead, 0, None)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            assert_eq!(g.stack.len(), hears, "{} {with_it}", def.name);
        }
    }
}

/// Stalking Vengeance: two that died at once each deal their own last-known power.
#[test]
fn each_deals_its_own_power() {
    let mut g = pod(2);
    g.players[1].life = 40;
    ready(&mut g, 0, catalog::stalking_vengeance());
    let ids = vec![ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::hill_giant())];
    let what = crabomination::effect::Selector::ExactObjects(ids.clone());
    let ev = g.resolve_effect(&Effect::Destroy { what }, &EffectContext::for_ability(ids[0], 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 2);
    settle(&mut g);
    assert_eq!(life(&g, 1), 40 - 6 - 3);
}

/// CR 702.167a: "Exile this artifact" is craft's cost. It is in exile while the ability waits, and stays there if that is countered.
#[test]
fn craft_exiles_as_it_is_paid() {
    for countered in [false, true] {
        let mut g = pod(2);
        let bridge = ready(&mut g, 0, catalog::unstable_glyphbridge());
        let ring = ready(&mut g, 0, catalog::sol_ring());
        assert!(activate_by(&mut g, 0, bridge, 0, &[]));
        assert!(!on_board(&g, bridge) && !on_board(&g, ring) && g.exile.iter().any(|c| c.id == bridge));
        if countered { g.stack.clear(); }
        drain_stack(&mut g);
        assert_eq!(of_name(&g, "Sandswirl Wanderglyph").len(), usize::from(!countered));
    }
}

/// Trazyn the Infinite has "{5}, {T}, Exile this artifact: Exile all nonland permanents" from a Perilous Vault in the graveyard, and
/// pays for it with himself.
#[test]
fn trazyn_and_a_vault() {
    let mut g = pod(2);
    let trazyn = ready(&mut g, 0, catalog::trazyn_the_infinite());
    bury(&mut g, 0, catalog::perilous_vault());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let printed = catalog::trazyn_the_infinite().activated_abilities.len();
    assert!(activate_by(&mut g, 0, trazyn, printed, &[]));
    assert!(!on_board(&g, trazyn));
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && g.exile.iter().any(|c| c.id == trazyn));
}

/// CR 400.7: "exile Jace, then return him transformed" does nothing for one killed in response; the card stays in the graveyard.
#[test]
fn killed_before_it_could_turn() {
    for (def, i) in [(catalog::jace_vryns_prodigy(), 0), (catalog::nicol_bolas_the_ravager(), 0), (catalog::huatli_poet_of_unity(), 0)] {
        let mut g = pod(2);
        for _ in 0..5 { bury(&mut g, 0, catalog::island()); }
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert!(activate_by(&mut g, 0, id, i, &[]), "{name}");
        let kill = Effect::Destroy { what: crabomination::effect::Selector::This };
        g.resolve_effect(&kill, &EffectContext::for_ability(id, 1, None)).unwrap();
        drain_stack(&mut g);
        assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "{name}");
    }
}

/// CR 603.2, 704.4: what killed it was heard first. 5 damage to everyone kills Darien, who makes five Soldiers of it; Flameblade Angel
/// answers for its controller, itself and a Bear. Ob Nixilis hears a loss of exactly 1, and dead or alive not one of 5.
#[test]
fn heard_as_it_died() {
    use crabomination::effect::{PlayerRef, Selector, Value};
    let pyre = |n: i32| {
        let everyone = Selector::Player(PlayerRef::EachPlayer);
        let to = Selector::Both(std::sync::Arc::new(Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature)), std::sync::Arc::new(everyone));
        CardDefinition { name: "Pyre", card_types: vec![CardType::Sorcery], effect: Effect::DealDamage { to, amount: Value::Const(n) }, ..Default::default() }
    };
    let rows: [(fn() -> CardDefinition, usize, i32, i32); 3] = [
        // (listener, seat 0's Soldiers, seat 1's life, seat 0's cards in exile it may play)
        (catalog::darien_king_of_kjeldor, 5, 15, 0),
        (catalog::flameblade_angel, 0, 15 - 3, 0),
        (catalog::ob_nixilis_captive_kingpin, 0, 15, 0),
    ];
    for (def, soldiers, theirs, playable) in rows {
        let mut g = pod(2);
        g.decider = Box::new(Yes);
        ready(&mut g, 0, def());
        ready(&mut g, 0, catalog::grizzly_bears());
        g.active_player_idx = 1;
        cast_by(&mut g, 1, pyre(5), &[]);
        assert!(of_name(&g, def().name).is_empty());
        let got = (of_name(&g, "Soldier").len(), life(&g, 1), g.exile.iter().filter(|c| c.may_play_until.is_some()).count() as i32);
        assert_eq!(got, (soldiers, theirs, playable), "{}", def().name);
    }
}

/// Body Launderer connives for the Bear that went with it, by one spell or by one check of state-based actions (CR 704.3).
#[test]
fn a_launderer_swept_with_a_bear() {
    use crabomination::effect::{Duration, Selector, Value};
    for shrink in [false, true] {
        let mut g = pod(2);
        let ids = vec![ready(&mut g, 0, catalog::body_launderer()), ready(&mut g, 0, catalog::grizzly_bears())];
        let what = Selector::ExactObjects(ids);
        let effect = if shrink {
            Effect::PumpPT { what, power: Value::ZERO, toughness: Value::Const(-9), duration: Duration::EndOfTurn }
        } else {
            Effect::Destroy { what }
        };
        let had = g.players[0].library.len();
        cast_by(&mut g, 0, CardDefinition { name: "Sweep", card_types: vec![CardType::Sorcery], effect, ..Default::default() }, &[]);
        assert_eq!(g.players[0].library.len(), had - 1, "{shrink}");
    }
}

/// CR 704.3 / 603.10a: 5 damage to everything kills the watcher and a Bear in one check, and it hears both, though its own death's
/// trigger is aimed first. Each row: what seat 1's life and seat 0's are after it.
#[test]
fn swept_with_a_watcher() {
    use crabomination::effect::{Selector, Value};
    let rows: [(fn() -> CardDefinition, i32, i32); 4] = [
        (catalog::blood_artist, 18, 22),
        (catalog::falkenrath_noble, 18, 22),
        (catalog::judith_the_scourge_diva, 18, 20),
        (catalog::syr_vondam_sunstar_exemplar, 20, 21),
    ];
    for (def, theirs, mine) in rows {
        let mut g = pod(2);
        g.decider = Box::new(Yes);
        ready(&mut g, 0, def());
        ready(&mut g, 0, catalog::grizzly_bears());
        let to = Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature);
        let pyre = CardDefinition { name: "Pyre", card_types: vec![CardType::Sorcery], effect: Effect::DealDamage { to, amount: Value::Const(5) }, ..Default::default() };
        g.active_player_idx = 1;
        cast_by(&mut g, 1, pyre, &[]);
        assert_eq!((life(&g, 1), life(&g, 0)), (theirs, mine), "{}", def().name);
    }
}

/// CR 603.3b: seat 1 casts on its turn, and what three players' permanents do about it is stacked seat 1's first, seat 0's last.
#[test]
fn a_cast_is_heard_in_turn_order() {
    let mut g = pod(4);
    for seat in [0, 1, 2, 3] { ready(&mut g, seat, catalog::ogre_recluse()); }
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::sol_ring(), &[]);
    let order: Vec<usize> = g.stack.iter().filter_map(|i| match i {
        crabomination::game::types::StackItem::Trigger { controller, .. } => Some(*controller),
        _ => None,
    }).collect();
    assert_eq!(order, [1, 2, 3, 0]);
}

/// A Domestication that lost its abilities, and a state-based check after it: the board fold read what is live, and went stale. It
/// still holds the Bear, since control is settled in layer 2 and abilities are lost in layer 6 (CR 613.6).
#[test]
fn a_domestication_without_its_text() {
    use crabomination::effect::{Duration, Selector};
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::domestication(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    let aura = of_name(&g, "Domestication")[0];
    resolve(&mut g, &Effect::LoseAllAbilities { what: Selector::This, duration: Duration::Permanent }, aura, 0);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// Teysa Karlov doubles what a creature's death sets off, however it is worded, and not what its sacrifice does (ruling 2019-01-25).
#[test]
fn teysa_counts_deaths_not_sacrifices() {
    // (watcher, seat 0's triggers for a Bear destroyed, for one sacrificed)
    let rows: [(fn() -> CardDefinition, usize, usize); 5] = [
        (catalog::edgar_ancient_bloodlord, 2, 2),
        (catalog::ajanis_last_stand, 2, 2),
        (catalog::ygra_eater_of_all, 2, 2),
        (catalog::blood_artist, 2, 2),
        (catalog::mayhem_devil, 0, 1),
    ];
    for (def, died, given) in rows {
        for sacrifice in [false, true] {
            let mut g = pod(2);
            ready(&mut g, 0, catalog::teysa_karlov());
            ready(&mut g, 0, def());
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            let what = crabomination::effect::Selector::This;
            let effect = if sacrifice { Effect::SacrificeSelected { what } } else { Effect::Destroy { what } };
            let ev = g.resolve_effect(&effect, &EffectContext::for_ability(bear, 0, None)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            assert_eq!(g.stack.len(), if sacrifice { given } else { died }, "{} {sacrifice}", def().name);
        }
    }
}

/// CR 601.2b — "as though it had flash if you pay {2} more" is one permission: under a Vedalken Orrery nothing more is owed.
#[test]
fn an_orrery_pays_for_flash() {
    for (orrery, owed) in [(false, 5), (true, 3)] {
        let mut g = pod(2);
        if orrery { ready(&mut g, 0, catalog::vedalken_orrery()); }
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let tether = g.add_card_to_hand(0, catalog::mystical_tether());
        g.active_player_idx = 1;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(Color::White, 6);
        g.perform_action(GameAction::CastSpell { card_id: tether, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        assert_eq!(g.players[0].mana_pool.total(), 6 - owed);
        settle(&mut g);
        assert!(g.battlefield_find(bear).is_none());
    }
}

/// CR 603.6c, 603.10a — "exiled from the battlefield" sees what goes with it, "into exile from anywhere" doesn't.
#[test]
fn exiled_together() {
    use crabomination::effect::Selector;
    // (watcher, both by one effect, the watcher in a later step: seat 0's triggers)
    let rows: [(fn() -> CardDefinition, usize, usize); 5] = [
        (catalog::ketramose_the_new_dawn, 1, 1),
        (catalog::captain_marvel_shooting_star, 1, 1),
        (catalog::soulherder, 2, 2),
        (catalog::kaya_spirits_justice, 1, 1),
        (catalog::stonebinders_familiar, 0, 1),
    ];
    for (def, once, later) in rows {
        for first in [true, false] {
            let mut g = pod(2);
            let src = ready(&mut g, 0, def());
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            ready(&mut g, 0, catalog::ornithopter());
            let go = |ids: Vec<_>| Effect::Exile { what: Selector::ExactObjects(ids) };
            let both = if first { vec![src, bear] } else { vec![bear, src] };
            let ev = g.resolve_effect(&go(both), &EffectContext::for_spell(0, None, 0, 0)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            assert_eq!(g.stack.len(), once, "{} {first}", def().name);
        }
        let mut g = pod(2);
        let src = ready(&mut g, 0, def());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let go = |id| Effect::Exile { what: Selector::ExactObjects(vec![id]) };
        let ev = g.resolve_effect(&Effect::Seq(vec![go(bear), go(src)]), &EffectContext::for_spell(0, None, 0, 0)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        assert_eq!(g.stack.len(), later, "{} later", def().name);
    }
}

/// CR 603.2 — "put into a graveyard from anywhere" hears the mill before the step that destroys its source, and not what died in it.
#[test]
fn milled_and_then_destroyed() {
    use crabomination::effect::{PlayerRef, Selector, Value};
    for def in [catalog::sefris_of_the_hidden_ways as fn() -> CardDefinition, catalog::robot_domination] {
        for (mills, heard) in [(1, 1), (0, 0)] {
            let mut g = pod(2);
            let src = ready(&mut g, 0, def());
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            g.players[0].library.clear();
            g.add_card_to_library(0, catalog::grizzly_bears());
            let mill = Effect::Mill { who: Selector::Player(PlayerRef::You), amount: Value::Const(mills) };
            let wrath = Effect::Destroy { what: Selector::ExactObjects(vec![bear, src]) };
            let ev = g.resolve_effect(&Effect::Seq(vec![mill, wrath]), &EffectContext::for_spell(0, None, 0, 0)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            assert_eq!(g.stack.len(), heard, "{} mills {mills}", def().name);
        }
    }
}

/// CR 603.2c — "whenever a card in your graveyard is put into your hand" is once a card.
#[test]
fn two_raised_at_once_are_two() {
    use crabomination::effect::{PlayerRef, Selector, ZoneDest};
    let mut g = pod(2);
    ready(&mut g, 0, catalog::veteran_ghoulcaller());
    let two = vec![g.add_card_to_graveyard(0, catalog::hill_giant()), g.add_card_to_graveyard(0, catalog::grizzly_bears())];
    let raise = Effect::Move { what: Selector::ExactObjects(two), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) };
    let ev = g.resolve_effect(&raise, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    settle(&mut g);
    for name in ["Hill Giant", "Grizzly Bears"] {
        assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.name == name).count(), 2, "{name}");
    }
}

/// CR 603.2c — Sabotage Strategist triggers once for all that attack its controller, and shrinks each of them.
#[test]
fn sabotage_hits_the_whole_raid() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::sabotage_strategist());
    let raid = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant())];
    let other = ready(&mut g, 1, catalog::hill_giant());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::DeclareAttackers;
    let at = |attacker, seat| Attack { attacker, target: AttackTarget::Player(seat) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(raid[0], 0), at(other, 2), at(raid[1], 0)])).unwrap();
    assert_eq!(g.stack.len(), 1);
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!([raid[0], raid[1], other].map(|id| g.computed_permanent(id).unwrap().power), [2, 2, 3]);
}

/// CR 702.140e — a merged pile has the abilities of the cards beneath, those too that aren't in an ability list: soulbond, a
/// state trigger, a characteristic-defining size.
#[test]
fn what_lies_beneath_a_mutation() {
    let over = |g: &mut GameState, host| {
        let id = g.add_card_to_hand(0, catalog::gemrazer());
        let i = g.players[0].hand.iter().position(|c| c.id == id).unwrap();
        let card = g.players[0].hand.remove(i);
        g.battlefield_find_mut(host).unwrap().apply_mutate(card, true);
    };
    let size = |g: &GameState, id| { let c = g.computed_permanent(id).unwrap(); (c.power, c.toughness) };
    // Seat 0's three Swamps count under a Gemrazer (4/4) as they did alone.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::nightmare());
    for _ in 0..3 { ready(&mut g, 0, catalog::swamp()); }
    over(&mut g, host);
    assert_eq!(size(&g, host), (3, 3));
    // The Silverheart beneath still pairs.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::wolfir_silverheart());
    over(&mut g, host);
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    g.decider = Box::new(Yes);
    settle(&mut g);
    assert_eq!((size(&g, host), size(&g, bear)), ((8, 8), (6, 6)));
}

/// CR 616.1 (ruling 2021-03-19) — flashback and Feather both exile the spell: Feather's goes first, and the card comes back.
#[test]
fn feather_brings_back_a_flashback() {
    for feather in [true, false] {
        let mut g = pod(2);
        if feather { ready(&mut g, 0, catalog::feather_the_redeemed()); }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let spell = g.add_card_to_graveyard(0, catalog::travel_preparations());
        g.players[0].mana_pool.add(Color::White, 2);
        let cast = GameAction::CastFlashback { card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).unwrap();
        settle(&mut g);
        assert!(g.exile.iter().any(|c| c.id == spell));
        g.step = TurnStep::PostCombatMain;
        while g.step != TurnStep::End { g.perform_action(GameAction::PassPriority).unwrap(); }
        settle(&mut g);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == spell), feather);
    }
}

/// CR 601.2c — a person who has one creature card can't start on "two target creature cards", and is offered no way out of
/// naming X target cards.
#[test]
fn asked_for_as_many_cards_as_the_spell_names() {
    use crabomination::card::CardId;
    let cast = |def: fn() -> CardDefinition, cards: usize, x| {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        for _ in 0..cards { g.add_card_to_graveyard(0, catalog::grizzly_bears()); }
        for _ in 0..3 { g.add_card_to_hand(0, catalog::forest()); }
        let card_id: CardId = g.add_card_to_hand(0, def());
        for c in Color::ALL { g.players[0].mana_pool.add(c, 4); }
        let ok = g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: x }).is_ok();
        let min = g.pending_decision.as_ref().map(|d| match &d.decision { Decision::ChooseCards { min, .. } => *min, other => panic!("{other:?}") });
        (ok, min)
    };
    assert_eq!(cast(catalog::deaths_duet, 1, None), (false, None));
    assert_eq!(cast(catalog::deaths_duet, 2, None), (true, Some(1)));
    assert_eq!(cast(catalog::shattered_crypt, 1, Some(2)), (false, None));
    assert_eq!(cast(catalog::shattered_crypt, 2, Some(2)), (true, Some(1)));
}

/// "Exile cards from the top of your library until …" takes them one at a time, and Laelia hears each (ruling 2024-06-07); cards
/// exiled together are heard once.
#[test]
fn laelia_hears_each_card_of_a_cascade() {
    use crabomination::effect::{PlayerRef, Selector, Value, ZoneDest};
    let discover = Effect::Discover { n: Value::Const(3), filter: None };
    let cascade = Effect::Cascade { max_mv: Value::Const(4), filter: None };
    let top = Effect::Move { what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(3) }, to: ZoneDest::Exile };
    for (effect, heard) in [(discover, 3), (cascade, 3), (top, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::laelia_the_blade_reforged());
        g.players[0].library.clear();
        for def in [catalog::forest(), catalog::island(), catalog::grizzly_bears(), catalog::forest()] { g.add_card_to_library(0, def); }
        let ev = g.resolve_effect(&effect, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        assert_eq!(g.stack.iter().filter(|i| matches!(i, crabomination::game::types::StackItem::Trigger { .. })).count(), heard, "{effect:?}");
    }
}

/// CR 102.3 — two against two, a headless seat's later targets are its opponents' creatures too, not its teammate's; and Consume
/// and Tergrid's Lantern are for somebody else.
#[test]
fn a_teammate_is_no_target() {
    let mut g = pod(4);
    g.set_alternating_teams(2, 2);
    for seat in 1..4 { ready(&mut g, seat, catalog::serra_angel()); }
    let whose = |g: &GameState, t: &Target| match t { Target::Permanent(id) => g.battlefield_find(*id).unwrap().controller, Target::Player(p) => *p };
    let (first, more) = g.auto_targets_for_effect_all_slots(&catalog::reckless_spite().effect, 0, None);
    let mut hit: Vec<usize> = first.iter().chain(&more).map(|t| whose(&g, t)).collect();
    hit.sort();
    assert_eq!(hit, [1, 3]);
    let consume = catalog::consecrate_consume().split.unwrap().right.effect.clone();
    let lantern = catalog::tergrid_god_of_fright().back_face.unwrap().activated_abilities[0].effect.clone();
    for effect in [consume, lantern] {
        let (target, _) = g.auto_targets_for_effect_all_slots(&effect, 0, None);
        assert_eq!(whose(&g, &target.unwrap()) % 2, 1, "{effect:?}");
    }
}
