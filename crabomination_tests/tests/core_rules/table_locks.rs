//! CR 101.2 — "can't" beats "can", whichever arm carries the effect out: what `meta_sweep`'s lock modes found going
//! round a lock (Grafdigger's Cage, Sigarda, Solemnity, Platinum Emperion, Doubling Season's entering counters).

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardDefinition, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, StaticEffect};
use crabomination::game::effects::EffectContext;
use crabomination::game::*;

type Def = fn() -> CardDefinition;

/// Seat 0's library: `n` copies of `def` and nothing else.
fn library_of(g: &mut GameState, p: usize, def: Def, n: usize) {
    g.players[p].library.clear();
    for _ in 0..n {
        g.add_card_to_library(p, def());
    }
}

fn entered(g: &GameState, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == name).count()
}

/// Ruling 2019-07-12 — creature cards in libraries don't enter past Grafdigger's Cage: a dig, a reveal, a polymorph.
/// They stay in the library.
#[test]
fn a_dig_does_not_get_past_the_cage() {
    let digs: [(Def, bool); 9] = [
        (catalog::collected_company, false),
        (catalog::see_the_unwritten, false),
        (catalog::storm_the_festival, false),
        (catalog::turntimber_symbiosis, false),
        (catalog::polymorph, true),
        (catalog::transmogrify, true),
        (catalog::reweave, true),
        (catalog::mass_polymorph, false),
        (catalog::reality_scramble, true),
    ];
    for caged in [false, true] {
        for (dig, aimed) in digs {
            let mut g = game(2);
            library_of(&mut g, 0, catalog::runeclaw_bear, 10);
            let mine = g.add_card_to_battlefield(0, catalog::craw_wurm());
            if caged {
                g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
            }
            let name = dig().name;
            play(&mut g, 0, dig(), aimed.then(|| perm(mine)).flatten());
            assert_eq!(entered(&g, "Runeclaw Bear") > 0, !caged, "{name}, caged: {caged}");
            if caged {
                let p = &g.players[0];
                let bears = |c: &&crabomination::card::CardInstance| c.definition.name == "Runeclaw Bear";
                let (held, buried) = (p.library.iter().filter(bears).count(), p.graveyard.iter().filter(bears).count());
                // "Put the rest into your graveyard" is all that leaves it.
                assert!(held + buried == 10 && held >= 2, "{name}: {held} in the library, {buried} buried");
            }
        }
    }
}

/// Ruling 2019-07-12 — no card at all is manifested from a library under the Cage.
#[test]
fn nothing_is_manifested_past_the_cage() {
    for caged in [false, true] {
        for (card, top) in [(catalog::cloudform as Def, catalog::lightning_bolt as Def), (catalog::soul_summons, catalog::forest)] {
            let mut g = game(2);
            library_of(&mut g, 0, top, 3);
            if caged {
                g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
            }
            play(&mut g, 0, card(), None);
            assert_eq!(g.battlefield.iter().any(|c| c.face_down), !caged, "{}", card().name);
            assert_eq!(g.players[0].library.len(), if caged { 3 } else { 2 });
            assert!(!g.players[0].library.iter().any(|c| c.face_down));
        }
    }
}

/// Sigarda, Host of Herons rulings (2018-12-07): a sacrifice an opponent's spell or ability forces doesn't happen, though
/// the effect has each player do it.
#[test]
fn sigarda_stops_each_player_sacrifices_too() {
    for (card, own) in [
        (catalog::plaguecrafter as Def, false),
        (catalog::momentum_breaker, false),
        (catalog::goblin_assassin, false),
        (catalog::tariff, false),
        (catalog::fatal_grudge, true),
        (catalog::largepox, false),
    ] {
        let mut g = game(2);
        if own {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let sigarda = g.add_card_to_battlefield(1, catalog::sigarda_host_of_herons());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
        // Tails for everybody (Goblin Assassin).
        script(&mut g, vec![DecisionAnswer::Bool(false), DecisionAnswer::Bool(false)]);
        play(&mut g, 0, card(), None);
        assert!([sigarda, bear, ring].iter().all(|&c| on_board(&g, c)), "{}", card().name);
    }
}

/// The same rulings: "unless you sacrifice" and "may sacrifice" offer nothing. And Tajuru Preserver's: a cost of your own is
/// yours to pay, though an opponent's ability is resolving.
#[test]
fn sigarda_offers_no_sacrifice() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::sigarda_host_of_herons());
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let life = g.players[1].life;
    let hand = g.players[1].hand.len();
    play(&mut g, 0, catalog::thornplate_intimidator(), None);
    assert!(on_board(&g, ring));
    assert!(g.players[1].life == life - 3 || g.players[1].hand.len() + 1 == hand);

    // Land Equilibrium's replacement has an opponent behind it as well.
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::land_equilibrium());
    g.add_card_to_battlefield(1, catalog::sigarda_host_of_herons());
    let old = g.add_card_to_battlefield(1, catalog::forest());
    let new = g.add_card_to_hand(1, catalog::island());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::PlayLand(new)).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, old) && on_board(&g, new));
}

/// Doubling Season ruling 2024-11-08 — battles enter with double their defense counters; and a planeswalker token with double
/// its loyalty (CR 306.5b, 310.4b, 614.16).
#[test]
fn entering_defense_and_a_tokens_loyalty_double() {
    let siege = |seasons: usize| {
        let mut g = game(2);
        for _ in 0..seasons {
            g.add_card_to_battlefield(0, catalog::doubling_season());
        }
        let id = play(&mut g, 0, catalog::invasion_of_belenon(), None);
        g.battlefield_find(id).unwrap().counter_count(CounterType::Defense)
    };
    assert_eq!((siege(0), siege(1), siege(2)), (5, 10, 20));

    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::doubling_season());
    let jace = std::sync::Arc::new(catalog::jace_beleren());
    let mut events = vec![];
    let copy = Effect::CreateTokenCopyOf {
        who: crabomination::effect::PlayerRef::You,
        count: crabomination::effect::Value::ONE,
        source: Selector::Target(0),
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: true,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    let model = g.add_card_to_battlefield(1, (*jace).clone());
    let ctx = EffectContext::for_spell(0, perm(model), 0, 0);
    events.extend(g.resolve_effect(&copy, &ctx).unwrap());
    let loyalty: Vec<u32> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.counter_count(CounterType::Loyalty)).collect();
    assert_eq!(loyalty, [6, 6]);
}

/// CR 122.1 — Rasputin Dreamweaver's own cap came before the lock: a dream counter landed under Solemnity.
#[test]
fn rasputin_dreams_no_more_under_solemnity() {
    let mut g = game(2);
    let r = g.add_card_to_battlefield(0, catalog::rasputin_dreamweaver());
    assert_eq!(g.scaled_counter_count_on(r, CounterType::Dream, 3), 3);
    g.battlefield_find_mut(r).unwrap().add_counters(CounterType::Dream, 6);
    assert_eq!(g.scaled_counter_count_on(r, CounterType::Dream, 3), 1);
    g.add_card_to_battlefield(1, catalog::solemnity());
    assert_eq!(g.scaled_counter_count_on(r, CounterType::Dream, 1), 0);
}

/// CR 119.4 — under Platinum Emperion no life can be paid, so "pay any amount of life" pays 0 (it panicked).
#[test]
fn any_amount_of_life_may_be_none() {
    for card in [catalog::minion_of_the_wastes as Def, catalog::nameless_race] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::platinum_emperion());
        // 0/0, so it dies as it enters.
        let id = play(&mut g, 0, card(), None);
        assert_eq!(g.players[0].life, 20);
        assert!(buried(&g, 0, id));
    }
}

/// Madcap Experiment deals its damage: Platinum Emperion's or a prevention's to stop, not a loss of life. (Its duel text is
/// frozen; a Commander deck plays this one.)
#[test]
fn madcap_experiment_deals_damage() {
    let card = catalog::commander_text(&catalog::madcap_experiment()).expect("a corrected text");
    for shielded in [false, true] {
        let mut g = game(2);
        library_of(&mut g, 0, catalog::forest, 3);
        let n = g.players[0].library.len();
        g.players[0].library.insert(n, crabomination::card::CardInstance::new(CardId(90_001), catalog::sol_ring(), 0));
        if shielded {
            g.add_card_to_battlefield(0, body_with("Shield", StaticEffect::PreventAllDamageToController));
        }
        play(&mut g, 0, card.clone(), None);
        assert_eq!(entered(&g, "Sol Ring"), 1);
        assert_eq!(g.players[0].life, if shielded { 20 } else { 16 });
    }
}

fn body_with(name: &'static str, effect: StaticEffect) -> CardDefinition {
    let mut d = body(name, 1, 1, vec![]);
    d.static_abilities.push(crabomination::card::StaticAbility { description: "", effect });
    d
}

/// CR 701.23 — "search the top third of your library" is a search: a lock on those stops it.
#[test]
fn assemble_the_team_is_a_search() {
    for locked in [false, true] {
        let mut g = game(2);
        library_of(&mut g, 0, catalog::forest, 7);
        if locked {
            g.add_card_to_battlefield(1, body_with("Lock", StaticEffect::PlayersCantSearchLibraries));
        }
        let hand = g.players[0].hand.len();
        play(&mut g, 0, catalog::assemble_the_team(), None);
        assert_eq!(g.players[0].hand.len() - hand, usize::from(!locked));
    }
}

/// CR 614.12 — what an "as this enters" effect does is heard: life paid, a die rolled, a creature devoured, each once.
#[test]
fn what_an_as_enters_effect_does_is_heard() {
    // "Whenever you lose life" and a shockland's 2.
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::vilis_broker_of_blood());
    let hand = g.players[0].hand.len();
    let land = g.add_card_to_hand(0, catalog::godless_shrine());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[0].hand.len() - hand), (18, 2));

    // Devour and "whenever a creature dies".
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let bears: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    let life = g.players[1].life;
    script(&mut g, vec![DecisionAnswer::Cards(bears)]);
    play(&mut g, 0, catalog::mycoloth(), None);
    let eaten = g.players[0].graveyard.iter().filter(|c| c.definition.is_creature()).count();
    assert_eq!(eaten, 2);
    assert_eq!((life - g.players[1].life) as usize, eaten);
}

/// Tamiyo, Collector of Tales: only opponents' spells and abilities. Your own "you may discard a card" is yours.
#[test]
fn tamiyo_leaves_your_own_discards_alone() {
    let rummage = |by: usize| {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::tamiyo_collector_of_tales());
        let spare = g.add_card_to_hand(0, catalog::forest());
        script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![spare])]);
        let may = Effect::MayDiscard {
            description: "Discard a card?".into(),
            count: crabomination::effect::Value::ONE,
            then: Box::new(Effect::Noop),
            else_: None,
        };
        let asked = Effect::EachPlayerDoes { who: crabomination::effect::PlayerRef::Seat(0), body: Box::new(may) };
        g.resolve_effect(&asked, &EffectContext::for_spell(by, None, 0, 0)).unwrap();
        g.players[0].graveyard.iter().any(|c| c.id == spare)
    };
    assert!(rummage(0) && !rummage(1));
}

/// CR 610.3 — the card a dead Banisher Priest gives back enters once: one Soul Warden, one life; and Skyclave Apparition's
/// token is a token its owner created.
#[test]
fn what_a_dead_exiler_gives_back_is_heard_once() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::soul_warden());
    let priest = play(&mut g, 0, catalog::banisher_priest(), perm(bear));
    assert!(!on_board(&g, bear));
    let life = g.players[1].life;
    play(&mut g, 1, catalog::murder(), perm(priest));
    assert!(on_board(&g, bear) && !on_board(&g, priest));
    assert_eq!(g.players[1].life, life + 1);
}

/// CR 701.23 — a search for "a card" reveals nothing, however few cards Aven Mindcensor lets it look at.
#[test]
fn a_shallow_tutor_reveals_nothing() {
    let mut g = game(2);
    library_of(&mut g, 0, catalog::craw_wurm, 7);
    g.add_card_to_battlefield(1, catalog::aven_mindcensor());
    let hand = g.players[0].hand.len();
    play(&mut g, 0, catalog::demonic_tutor(), None);
    assert_eq!(g.players[0].hand.len(), hand + 1);
    let found = g.players[0].hand.last().unwrap();
    assert_eq!((found.definition.name, found.known_to), ("Craw Wurm", 0));
}

/// CR 614.17 — a found land stays in the library past Worms of the Earth, whichever way the search asked.
#[test]
fn no_land_is_fetched_past_worms_of_the_earth() {
    for (wormy, asked) in [(false, true), (true, true), (true, false)] {
        let mut g = game(2);
        library_of(&mut g, 0, catalog::forest, 3);
        if wormy {
            g.add_card_to_battlefield(1, catalog::worms_of_the_earth());
        }
        if asked {
            let forest = g.players[0].library[0].id;
            script(&mut g, vec![DecisionAnswer::Search(Some(forest))]);
        }
        play(&mut g, 0, catalog::rampant_growth(), None);
        assert_eq!((entered(&g, "Forest"), g.players[0].library.len()), if wormy { (0, 3) } else { (1, 2) });
    }
}

/// Tamiyo, Collector of Tales against "each player discards down to the fewest": the shielded hand stays, and the
/// effect ends.
#[test]
fn balance_leaves_a_shielded_hand() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::tamiyo_collector_of_tales());
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::forest());
    }
    let held = g.players[1].hand.len();
    play(&mut g, 0, catalog::balance(), None);
    assert!(g.players[0].hand.len() < held && g.players[1].hand.len() == held);
}

/// CR 101.2 — "you may cast your commander" meets Drannith Magistrate, and Teferi off a sorcery's timing.
#[test]
fn geode_golem_meets_the_magistrate() {
    let locks: [Option<Def>; 3] = [None, Some(catalog::drannith_magistrate), Some(catalog::teferi_time_raveler)];
    for lock in locks {
        let mut g = game(2);
        if let Some(lock) = lock {
            g.add_card_to_battlefield(1, lock());
        }
        g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()]);
        let boss = g.players[0].commanders[0];
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        g.resolve_effect(&Effect::CastCommanderWithoutPaying, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, boss), lock.is_none());
    }
}

/// CR 111.2 — nor is a land token made under Worms of the Earth.
#[test]
fn no_land_token_past_worms_of_the_earth() {
    for wormy in [false, true] {
        let mut g = game(2);
        if wormy {
            g.add_card_to_battlefield(1, catalog::worms_of_the_earth());
        }
        let id = g.add_card_to_hand(0, catalog::awaken_the_woods());
        fund(&mut g, 0);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(2) })
            .expect("cast");
        drain_stack(&mut g);
        assert_eq!(entered(&g, "Forest Dryad"), if wormy { 0 } else { 2 });
    }
}

/// CR 118.9d — "without paying its mana cost" is not "without paying the tax": cascade under Sphere of Resistance, a
/// mana short and with it, and Trinisphere's three.
#[test]
fn a_free_spell_still_owes_the_tax() {
    let cases: [(Option<Def>, usize, bool); 6] = [
        (None, 0, true),
        (Some(catalog::sphere_of_resistance), 0, false),
        (Some(catalog::sphere_of_resistance), 1, true),
        (Some(catalog::trinisphere), 2, false),
        (Some(catalog::trinisphere), 3, true),
        // A creature spell is no business of Thalia's.
        (Some(catalog::thalia_guardian_of_thraben), 0, true),
    ];
    for (tax, spare, cast) in cases {
        let mut g = game(2);
        library_of(&mut g, 0, catalog::grizzly_bears, 5);
        if let Some(tax) = tax {
            g.add_card_to_battlefield(1, tax());
        }
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        for _ in 0..spare {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        let elf = put_on_stack(&mut g, 0, catalog::bloodbraid_elf(), None);
        g.players[0].mana_pool.empty();
        drain_stack(&mut g);
        assert!(on_board(&g, elf));
        let name = tax.map_or("nothing", |t| t().name);
        assert_eq!(entered(&g, "Grizzly Bears") > 0, cast, "{name}, {spare} spare");
        assert_eq!(g.battlefield.iter().filter(|c| c.tapped).count(), if cast { spare } else { 0 }, "{name}, {spare} spare");
    }
}

/// CR 613.7 — what an Aura or a static gave a creature goes with a "loses all abilities" that came later, and stands
/// over one that came first.
#[test]
fn a_later_strip_takes_the_granted_ability() {
    let grants: [(Def, bool); 2] = [(catalog::curious_obsession, true), (catalog::vile_consumption, false)];
    for (grant, aura) in grants {
        for strip_first in [false, true] {
            let mut g = game(2);
            let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            if strip_first {
                g.add_card_to_battlefield(1, catalog::humility());
            }
            let id = g.add_card_to_battlefield(0, grant());
            if aura {
                g.battlefield_find_mut(id).unwrap().attached_to = Some(bear);
            }
            if !strip_first {
                g.add_card_to_battlefield(1, catalog::humility());
            }
            let card = g.battlefield_find(bear).unwrap();
            assert_eq!(g.is_granted_an_ability(card), strip_first, "{}, strip first: {strip_first}", grant().name);
        }
    }
}

/// CR 102.3 / 810 — a teammate is no opponent: a static over "creatures with flying your opponents control", and "each
/// opponent may put".
#[test]
fn a_teammate_is_no_opponent() {
    let mut g = super::cr_recent71::two_headed_giant();
    let mate = g.teammates(0)[0];
    let foe = (1..4).find(|&s| s != mate).unwrap();
    let [ours, theirs] = [mate, foe].map(|s| g.add_card_to_battlefield(s, catalog::serra_angel()));
    g.add_card_to_battlefield(0, catalog::smog_elemental());
    assert_eq!((pt(&g, ours), pt(&g, theirs)), ((4, 4), (3, 3)));
    let [kept, put] = [mate, foe].map(|s| g.add_card_to_hand(s, catalog::craw_wurm()));
    let script_all = vec![DecisionAnswer::Cards(vec![put]), DecisionAnswer::Cards(vec![kept])];
    script(&mut g, script_all);
    play(&mut g, 0, catalog::tempting_wurm(), None);
    assert!(!on_board(&g, kept));
}

/// CR 205.1a — a God that isn't a creature is no God, by every reader (three-seat pod 34637).
#[test]
fn a_noncreature_god_is_no_god() {
    use crabomination::card::{CreatureType, SelectionRequirement as R};
    let mut g = game(2);
    let triad = g.add_card_to_battlefield(0, catalog::the_warring_triad());
    let gods = |g: &mut GameState| {
        let gods = Selector::EachPermanent(R::HasCreatureType(CreatureType::God).and(R::ControlledByYou));
        let amount = crabomination::effect::Value::count(gods);
        let life = g.players[0].life;
        g.resolve_effect(&Effect::GainLife { who: Selector::You, amount }, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
        g.players[0].life - life
    };
    assert_eq!(gods(&mut g), 0);
    for _ in 0..8 {
        g.add_card_to_graveyard(0, catalog::forest());
    }
    assert_eq!((gods(&mut g), pt(&g, triad)), (1, (5, 5)));
}
