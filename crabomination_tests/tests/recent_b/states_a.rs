//! What a permanent has been through, and the same thing done another way: found by `meta_sweep` `sized`, `shut`, `ways` and their kin.

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Perpetual, Selector, Value};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::{Color, ManaPool};

use super::cmdr_kit::*;

/// CR 613.4: a perpetual +1/+1 is over whatever set the base size, before it or after it.
#[test]
fn a_perpetual_boost_is_over_a_base_size() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let grow = |p, t| Effect::Perpetually {
        what: Selector::This,
        change: Box::new(Perpetual { pump: Some((Value::Const(p), Value::Const(t))), ..Default::default() }),
    };
    resolve(&mut g, &grow(1, 2), bear, 0);
    assert_eq!(pt(&g, bear), (3, 4));
    let frog = Effect::SetBasePT { what: Selector::This, power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn };
    resolve(&mut g, &frog, bear, 0);
    assert_eq!(pt(&g, bear), (2, 3));
    resolve(&mut g, &grow(1, 0), bear, 0);
    assert_eq!(pt(&g, bear), (3, 3));
    // "Has base power and toughness 5/5", perpetually, is under what it got before.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &grow(1, 2), bear, 0);
    let five = Perpetual { base_pt: Some((Value::Const(5), Value::Const(5))), ..Default::default() };
    resolve(&mut g, &Effect::Perpetually { what: Selector::This, change: Box::new(five) }, bear, 0);
    assert_eq!(pt(&g, bear), (6, 7));
}

/// CR 702.29e: typecycling is cycling. Stabilizer stops it, Fluctuator and New Perspectives pay for it, and it is a card cycled this turn.
#[test]
fn landcycling_is_cycling() {
    // Whether an Eternal Dragon ({2}: Plainscycling) is cycled off this much mana, with this in play.
    let cycled = |with: Option<fn() -> crabomination::card::CardDefinition>, mana: u32| {
        let mut g = pod(2);
        if let Some(d) = with { ready(&mut g, 0, d()); }
        g.add_card_to_library(0, catalog::plains());
        let dragon = hand(&mut g, 0, catalog::eternal_dragon());
        for _ in 0..7 { hand(&mut g, 0, catalog::grizzly_bears()); }
        g.players[0].mana_pool = ManaPool::default();
        g.players[0].mana_pool.add(Color::Red, mana);
        let ok = g.perform_action(GameAction::Landcycle { card_id: dragon }).is_ok();
        drain_stack(&mut g);
        assert_eq!(g.players[0].cards_cycled_this_turn, u32::from(ok));
        assert_eq!(in_graveyard(&g, 0, dragon), ok);
        ok
    };
    assert!(cycled(None, 2) && !cycled(None, 0));
    assert!(!cycled(Some(catalog::stabilizer), 2));
    assert!(cycled(Some(catalog::fluctuator), 0));
    assert!(cycled(Some(catalog::new_perspectives), 0));
}

/// CR 118.12: cards exiled to pay a cost, or out of a graveyard or library by whatever path, were put into exile from there.
#[test]
fn a_card_exiled_to_pay_a_cost_was_put_into_exile() {
    // Seat 0 exiles a creature card out of its graveyard: Dread Rider's cost.
    let paid = |watcher: crabomination::card::CardDefinition| {
        let mut g = pod(2);
        for _ in 0..6 { g.add_card_to_library(0, catalog::plains()); }
        let w = enters(&mut g, 0, watcher);
        let rider = ready(&mut g, 0, catalog::dread_rider());
        bury(&mut g, 0, catalog::grizzly_bears());
        let (hand, size) = (cards(&g, 0), pt(&g, w));
        assert!(activate(&mut g, rider, 0, &[crabomination::game::types::Target::Player(1)]));
        drain_stack(&mut g);
        (cards(&g, 0) - hand, pt(&g, w).0 - size.0)
    };
    assert_eq!(paid(catalog::ketramose_the_new_dawn()).0, 1);
    assert_eq!(paid(catalog::laelia_the_blade_reforged()).1, 1);
    assert_eq!(paid(catalog::rakshasa_vizier()).1, 1);
    assert_eq!(paid(catalog::stonebinders_familiar()).1, 1);
}

/// "Whenever a card is put into exile from anywhere": a spell exiled off the stack, a card off the library, each once.
#[test]
fn whatever_goes_into_exile_the_war_doctor_hears() {
    let mut g = pod(2);
    let doctor = enters(&mut g, 0, catalog::the_war_doctor());
    let ticks = |g: &GameState| count(g, doctor, CounterType::Time);
    // Think Twice, flashed back: exiled as it leaves the stack.
    let twice = bury(&mut g, 0, catalog::think_twice());
    for c in Color::ALL { g.players[0].mana_pool.add(c, 8); }
    for _ in 0..12 { g.add_card_to_library(0, catalog::plains()); }
    g.perform_action(GameAction::CastFlashback { card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, twice));
    assert_eq!(ticks(&g), 1);
    // Demonic Consultation: the six are one batch, what is dug through after them is in it too.
    cast(&mut g, catalog::demonic_consultation(), &[]);
    assert_eq!(ticks(&g), 2);
    // Swords to Plowshares: one creature, one counter.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(bear)]);
    assert_eq!(ticks(&g), 3);
}

/// CR 400.7 / 603.6c: "put into exile from the battlefield" isn't "from the graveyard".
#[test]
fn a_god_eternal_exiled_from_a_graveyard_stays_there() {
    let mut g = pod(2);
    let kefnet = bury(&mut g, 0, catalog::god_eternal_kefnet());
    let all = Effect::Exile { what: Selector::ExactObjects(vec![kefnet]) };
    let stone = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes(), yes()]);
    resolve(&mut g, &all, stone, 1);
    drain_stack(&mut g);
    assert!(exiled(&g, kefnet));
}

/// CR 118.7 / 602.2b: "Equip—Pay {3} or discard a card" owes a Suppression Field its {2} whichever way it is paid; a person says which.
#[test]
fn a_flail_equipped_by_a_discard_pays_the_tax() {
    let set = |field: bool, mana: u32| {
        let mut g = pod(2);
        g.players[0].hand.clear();
        if field { ready(&mut g, 1, catalog::suppression_field()); }
        let (flail, bear) = (ready(&mut g, 0, catalog::bloodthorn_flail()), ready(&mut g, 0, catalog::grizzly_bears()));
        let (cheap, dear) = (hand(&mut g, 0, catalog::ornithopter()), hand(&mut g, 0, catalog::craw_wurm()));
        g.players[0].mana_pool = ManaPool::default();
        g.players[0].mana_pool.add(Color::Red, mana);
        (g, GameAction::Equip { equipment: flail, target: bear }, cheap, dear)
    };
    for (field, mana, ok, left) in [(false, 0, true, 0), (true, 1, false, 1), (true, 2, true, 0)] {
        let (mut g, equip, cheap, _) = set(field, mana);
        assert_eq!(g.perform_action(equip).is_ok(), ok, "field {field}, {mana} mana");
        assert_eq!((in_graveyard(&g, 0, cheap), g.players[0].mana_pool.total()), (ok, left));
    }
    let (mut g, equip, cheap, dear) = set(false, 3);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    g.perform_action(equip).unwrap();
    g.submit_decision(DecisionAnswer::Cards(vec![dear])).unwrap();
    assert!(in_graveyard(&g, 0, dear) && in_hand(&g, 0, cheap));
    assert_eq!(g.players[0].mana_pool.total(), 3);
}

/// CR 601.2c: an opponent's Flagbearer is a target if it can be, whatever zone a spell is cast from and whatever it costs; and a spell cast
/// for an alternative cost checks every target, not the first alone.
#[test]
fn a_flagbearer_is_chosen_whatever_the_cast() {
    use crabomination::game::types::Target;
    // A Lava Dart flashed back, a Snuff Out for 4 life: at the Bear with a Flagbearer beside it, and at the Flagbearer.
    for at_bearer in [false, true] {
        let mut g = pod(2);
        let (bear, bearer) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::standard_bearer()));
        let at = if at_bearer { bearer } else { bear };
        ready(&mut g, 0, catalog::mountain());
        let bolt = bury(&mut g, 0, catalog::firebolt());
        for c in Color::ALL { g.players[0].mana_pool.add(c, 8); }
        let back = GameAction::CastFlashback { card_id: bolt, target: Some(perm(at)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(back).is_ok(), at_bearer);
        let mut g = pod(2);
        let (bear, bearer) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::standard_bearer()));
        ready(&mut g, 0, catalog::swamp());
        let snuff = hand(&mut g, 0, catalog::snuff_out());
        let at = if at_bearer { bearer } else { bear };
        let free = GameAction::CastSpellAlternative { card_id: snuff, pitch_card: None, target: Some(perm(at)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(free).is_ok(), at_bearer);
    }
    // Force of Vigor, pitched on an opponent's turn: a creature is no second target.
    let mut g = pod(2);
    let (ring, stone, bear) = (ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 1, catalog::mind_stone()), ready(&mut g, 1, catalog::grizzly_bears()));
    let force = hand(&mut g, 0, catalog::force_of_vigor());
    let pitch = hand(&mut g, 0, catalog::craw_wurm());
    (g.active_player_idx, g.priority.player_with_priority) = (1, 0);
    let aimed = |second: Target| {
        let cast = GameAction::CastSpellAlternative { card_id: force, pitch_card: Some(pitch), target: Some(perm(ring)), additional_targets: vec![second], mode: None, x_value: None };
        g.clone().perform_action(cast).is_ok()
    };
    assert_eq!([perm(bear), perm(stone)].map(aimed), [false, true]);
}

/// CR 601.2f / 702.37c: a spell cast face down for {3} is a colorless creature spell with no name, and costs more or less as one does.
#[test]
fn a_face_down_spell_is_taxed_and_discounted() {
    let costs = |with: Vec<crabomination::card::CardDefinition>| {
        let mut g = pod(2);
        for d in with { ready(&mut g, 0, d); }
        let morph = hand(&mut g, 0, catalog::exalted_angel());
        let paid = |n: u32| {
            let mut g = g.clone();
            g.players[0].mana_pool = ManaPool::default();
            g.players[0].mana_pool.add(Color::Red, n);
            g.perform_action(GameAction::CastFaceDown { card_id: morph }).is_ok()
        };
        (0..8).find(|&n| paid(n)).unwrap()
    };
    assert_eq!(costs(vec![]), 3);
    assert_eq!(costs(vec![catalog::sphere_of_resistance()]), 4);
    assert_eq!(costs(vec![catalog::ugin_the_ineffable()]), 1);
    assert_eq!(costs(vec![catalog::ugin_the_ineffable(), catalog::trinisphere()]), 3);
    assert_eq!(costs(vec![catalog::thalia_guardian_of_thraben()]), 3);
}

/// CR 601.3: a name forbidden is forbidden from exile too: Misthollow Griffin's own permission, a Giant back from its Adventure.
#[test]
fn a_name_forbidden_is_forbidden_from_exile() {
    for named in [false, true] {
        let mut g = pod(2);
        let griffin = hand(&mut g, 0, catalog::misthollow_griffin());
        let stone = ready(&mut g, 0, catalog::mind_stone());
        resolve(&mut g, &Effect::Exile { what: Selector::ExactObjects(vec![griffin]) }, stone, 0);
        if named {
            let mage = ready(&mut g, 1, catalog::meddling_mage());
            g.battlefield_find_mut(mage).unwrap().named_card = Some("Misthollow Griffin".into());
        }
        for c in Color::ALL { g.players[0].mana_pool.add(c, 8); }
        let cast = GameAction::CastAdventureCreature { card_id: griffin, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(cast).is_ok(), !named);
    }
}

/// CR 601.2b / 601.2f: how a Phyrexian symbol is paid is settled before the total cost is. Dismember for 4 life is {1}, and under a
/// Trinisphere {3}, whoever casts it.
#[test]
fn a_trinisphere_counts_no_life() {
    for (sphere, person) in [(false, false), (true, false), (false, true), (true, true)] {
        let cast = |mana: u32| {
            let mut g = pod(2);
            if sphere { ready(&mut g, 1, catalog::trinisphere()); }
            let bear = ready(&mut g, 1, catalog::grizzly_bears());
            let dismember = hand(&mut g, 0, catalog::dismember());
            g.players[0].mana_pool = ManaPool::default();
            g.players[0].mana_pool.add(Color::Red, mana);
            (g.players[0].wants_ui, g.players[0].manual_mana) = (person, person);
            let was = life(&g, 0);
            let cast = GameAction::CastSpell { card_id: dismember, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
            g.perform_action(cast).ok()?;
            if g.pending_decision.is_some() { g.submit_decision(DecisionAnswer::Amount(0)).ok()?; }
            Some((was - life(&g, 0), g.players[0].mana_pool.total()))
        };
        assert_eq!((cast(1), cast(3)), if sphere { (None, Some((4, 0))) } else { (Some((4, 0)), Some((4, 2))) }, "{sphere} {person}");
    }
}

/// CR 702.103b: a bestowed spell is an Aura spell and no creature spell, from the moment it is priced: Thalia taxes it, a Heartless Summoning
/// does not discount it, creature-only mana can't pay for it, a Steel Golem lets it be cast.
#[test]
fn a_bestowed_spell_is_priced_as_an_aura() {
    use crabomination::mana::SpendRestriction;
    // Boon Satyr's bestow is {3}{G}{G}.
    let set = |with: Option<crabomination::card::CardDefinition>| {
        let mut g = pod(2);
        if let Some(d) = with { ready(&mut g, 0, d); }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let satyr = hand(&mut g, 0, catalog::boon_satyr());
        g.players[0].mana_pool = ManaPool::default();
        (g, GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None })
    };
    let costs = |with| {
        let (g, cast) = set(with);
        (0..9).find(|&n| {
            let mut g = g.clone();
            g.players[0].mana_pool.add(Color::Green, n);
            g.perform_action(cast.clone()).is_ok()
        })
    };
    assert_eq!(costs(None), Some(5));
    assert_eq!(costs(Some(catalog::thalia_guardian_of_thraben())), Some(6));
    assert_eq!(costs(Some(catalog::heartless_summoning())), Some(5));
    assert_eq!(costs(Some(catalog::steel_golem())), Some(5));
    let (mut g, cast) = set(None);
    g.players[0].mana_pool.add_restricted(Color::Green, 5, SpendRestriction::CreatureOnly);
    assert!(g.perform_action(cast).is_err());
}

/// CR 115.7a: a spell flashed back is redirected as one cast from the hand is.
#[test]
fn a_flashback_is_captured_by_the_consulate() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = ready(&mut g, 0, catalog::captured_by_the_consulate());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    let bolt = bury(&mut g, 1, catalog::firebolt());
    (g.active_player_idx, g.priority.player_with_priority) = (1, 1);
    for c in Color::ALL { g.players[1].mana_pool.add(c, 8); }
    let cast = GameAction::CastFlashback { card_id: bolt, target: Some(crabomination::game::types::Target::Player(2)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 2), on_board(&g, bear)), (20, false));
}

/// CR 704.5p, 702.16d: what was an Equipment only for a Bludgeon Brawl is attached to nothing without it, or to a creature with
/// protection from it.
#[test]
fn gear_for_a_brawl_falls_off_after_it() {
    let worn = |part: fn(&mut GameState, crabomination::card::CardId, crabomination::card::CardId)| {
        let mut g = pod(2);
        let brawl = ready(&mut g, 0, catalog::bludgeon_brawl());
        let (ring, bear) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::grizzly_bears()));
        flood(&mut g, 0);
        g.perform_action(GameAction::Equip { equipment: ring, target: bear }).expect("equip {1}");
        drain_stack(&mut g);
        assert_eq!(pt(&g, bear), (3, 2));
        part(&mut g, brawl, bear);
        (g.battlefield_find(ring).unwrap().attached_to.is_some(), pt(&g, bear))
    };
    assert_eq!(worn(|_, _, _| ()), (true, (3, 2)));
    assert_eq!(worn(|g, brawl, _| destroy(g, brawl)), (false, (2, 2)));
    let shield = |g: &mut GameState, _, bear| {
        let kw = crabomination::card::Keyword::ProtectionFromCardType(crabomination::card::CardType::Artifact);
        resolve(g, &Effect::GrantKeyword { what: Selector::This, keyword: kw, duration: Duration::EndOfTurn }, bear, 0);
        g.check_state_based_actions();
    };
    assert_eq!(worn(shield), (false, (2, 2)));
}

/// CR 601.2b, 601.2f: {2/G}{2/G} paid {G}{G} is two mana, and a Trinisphere asks for the third.
#[test]
fn a_trinisphere_counts_a_twobrid_as_it_is_paid() {
    for (sphere, green, red, left) in [
        (false, 2, 0, Some(0)), (true, 2, 0, None), (true, 3, 0, Some(0)), (true, 1, 2, Some(0)), (true, 0, 3, None), (true, 0, 4, Some(0)),
    ] {
        let mut g = pod(2);
        if sphere { ready(&mut g, 1, catalog::trinisphere()); }
        let card = hand(&mut g, 0, catalog::wildgrowth_archaic());
        g.players[0].mana_pool = ManaPool::default();
        g.players[0].mana_pool.add(Color::Green, green);
        g.players[0].mana_pool.add(Color::Red, red);
        let cast = GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None };
        let paid = g.perform_action(cast).is_ok().then(|| g.players[0].mana_pool.total());
        assert_eq!(paid, left, "{sphere} {green} {red}");
    }
}

/// CR 601.2f: a way to cast is offered at the price it takes, taxes and discounts in it.
#[test]
fn a_label_names_what_is_paid() {
    use crabomination::net::HandCardView;
    let labels = |with: Option<crabomination::card::CardDefinition>| {
        let mut g = pod(2);
        if let Some(d) = with { ready(&mut g, 1, d); }
        let lark = hand(&mut g, 0, catalog::vesperlark());
        let bolt = bury(&mut g, 0, catalog::firebolt());
        let spy = bury(&mut g, 0, catalog::baithook_angler());
        let v = crabomination::server::view::project(&g, 0);
        let me = &v.players[0];
        let evoke = me.hand.iter().find_map(|c| match c { HandCardView::Known(k) if k.id == lark => Some(k.alt_cost_label.clone()), _ => None });
        let grave = |id| me.graveyard.iter().find(|c| c.id == id).unwrap();
        let mana = |c: &Option<crabomination::mana::ManaCost>| c.as_ref().unwrap().cmc();
        (evoke.unwrap(), mana(&grave(bolt).flashback_cost), mana(&grave(spy).disturb_cost))
    };
    assert_eq!(labels(None), ("{1}{W}".into(), 5, 2));
    assert_eq!(labels(Some(catalog::sphere_of_resistance())), ("{2}{W}".into(), 6, 3));
    assert_eq!(labels(Some(catalog::helm_of_awakening())), ("{W}".into(), 4, 1));
    // The back of an Angler is an Aura-less creature: Thalia lets it be, and taxes the Firebolt.
    assert_eq!(labels(Some(catalog::thalia_guardian_of_thraben())), ("{1}{W}".into(), 6, 2));
}

/// CR 602.2b, 601.2f: an ability is labelled with what it takes, equip among them.
#[test]
fn an_ability_is_labelled_with_its_price() {
    let labels = |with: Option<(usize, crabomination::card::CardDefinition)>| {
        let mut g = pod(2);
        if let Some((seat, d)) = with { ready(&mut g, seat, d); }
        let (hatchling, maul) = (ready(&mut g, 0, catalog::figure_of_destiny()), ready(&mut g, 0, catalog::loxodon_warhammer()));
        let v = crabomination::server::view::project(&g, 0);
        let at = |id| v.battlefield.iter().find(|c| c.id == id).unwrap();
        (at(hatchling).abilities[2].cost_label.clone(), at(maul).equip_label.clone())
    };
    let six = "{R/W}{R/W}{R/W}{R/W}{R/W}{R/W}";
    assert_eq!(labels(None), (six.into(), "Equip {3}".into()));
    assert_eq!(labels(Some((1, catalog::suppression_field()))), (format!("{{2}}{six}"), "Equip {5}".into()));
    assert_eq!(labels(Some((0, catalog::auriok_steelshaper()))), (six.into(), "Equip {2}".into()));
    let table = |with: bool| {
        let mut g = pod(2);
        let table = ready(&mut g, 0, catalog::bargaining_table());
        g.players[1].hand.clear();
        for _ in 0..3 { hand(&mut g, 1, catalog::island()); }
        if with { ready(&mut g, 1, catalog::suppression_field()); }
        let v = crabomination::server::view::project(&g, 0);
        v.battlefield.iter().find(|c| c.id == table).unwrap().abilities[0].cost_label.clone()
    };
    assert_eq!((table(false), table(true)), ("{3}, {T}".into(), "{5}, {T}".into()));
}

/// CR 601.2f, 903.8: a card in hand, and a commander, is shown with the price it has now where that isn't what is printed.
#[test]
fn a_card_shows_its_price() {
    let mut g = pod(3);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let act = hand(&mut g, 0, catalog::blasphemous_act());
    let chief = g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()])[0];
    let price = |g: &GameState, id| {
        let v = crabomination::server::view::project(g, 0);
        v.players[0].hand.iter().chain(&v.players[0].command).find_map(|c| match c {
            crabomination::net::HandCardView::Known(k) if k.id == id => Some(k.price.as_ref().map(|p| p.summary())),
            _ => None,
        }).unwrap()
    };
    assert_eq!((price(&g, bear), price(&g, act), price(&g, chief)), (None, None, None));
    for _ in 0..3 { ready(&mut g, 1, catalog::grizzly_bears()); }
    assert_eq!(price(&g, act).as_deref(), Some("{5}{R}"));
    g.commander_cast_count.insert(chief, 2);
    let printed = g.players[0].command[0].definition.cost.cmc();
    ready(&mut g, 1, catalog::sphere_of_resistance());
    assert_eq!((price(&g, bear).as_deref(), price(&g, act).as_deref()), (Some("{2}{G}"), Some("{6}{R}")));
    let v = crabomination::server::view::project(&g, 0);
    let crabomination::net::HandCardView::Known(k) = &v.players[0].command[0] else { panic!() };
    assert_eq!(k.price.as_ref().unwrap().cmc(), printed + 4 + 1);
}

/// CR 602.2b: cycling and ninjutsu are labelled with their taxes and discounts too.
#[test]
fn cycling_is_labelled_with_its_price() {
    let label = |with: &[fn() -> crabomination::card::CardDefinition]| {
        let mut g = pod(2);
        for d in with { ready(&mut g, 0, d()); }
        let dragon = hand(&mut g, 0, catalog::eternal_dragon());
        crabomination::server::view::project(&g, 0).players[0].hand.iter().find_map(|c| match c {
            crabomination::net::HandCardView::Known(k) if k.id == dragon => Some(k.landcycling_cost_label.clone()),
            _ => None,
        }).unwrap()
    };
    assert_eq!((label(&[]), label(&[catalog::suppression_field])), ("{2}".to_string(), "{4}".to_string()));
    assert_eq!(label(&[catalog::fluctuator, catalog::suppression_field]), "{2}");
}

/// CR 606.4, 601.2f: a loyalty ability shows what it puts on or takes off, Carth's additional [+1] in it; an Adventure its price.
#[test]
fn loyalty_is_shown_as_it_is_paid() {
    let shown = |carth: bool| {
        let mut g = pod(2);
        if carth { ready(&mut g, 0, catalog::carth_the_lion()); }
        let jace = ready(&mut g, 0, catalog::jace_beleren());
        let v = crabomination::server::view::project(&g, 0);
        v.battlefield.iter().find(|c| c.id == jace).unwrap().loyalty_abilities.iter().map(|a| a.loyalty_cost).collect::<Vec<_>>()
    };
    assert_eq!((shown(false), shown(true)), (vec![2, -1, -10], vec![3, 0, -9]));
}

/// CR 702.170a: Doc Aurlock's plots cost less from the hand, not off the library as Fblthp has it.
#[test]
fn a_bear_plots_out_of_the_hand() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doc_aurlock_grizzled_genius());
    ready(&mut g, 0, catalog::fblthp_lost_on_the_range());
    let held = hand(&mut g, 0, catalog::longhorn_sharpshooter());
    let top = on_top(&mut g, 0, catalog::craw_wurm());
    let mut plot = |id, mana: u32| {
        g.players[0].mana_pool = ManaPool::default();
        g.players[0].mana_pool.add(Color::Red, mana);
        g.players[0].mana_pool.add(Color::Green, 2);
        g.perform_action(GameAction::Plot { card_id: id }).ok().map(|_| g.players[0].mana_pool.total())
    };
    // {3}{R}, two less; {4}{G}{G}, no less.
    assert_eq!((plot(top, 3), plot(top, 4), plot(held, 1)), (None, Some(0), Some(1)));
}

/// CR 601.2f: escape, and a card lent out of exile, are shown at what they take.
#[test]
fn escape_and_a_loan_are_priced() {
    let shown = |with: Option<crabomination::card::CardDefinition>| {
        let mut g = pod(2);
        if let Some(d) = with { ready(&mut g, 1, d); }
        let ox = bury(&mut g, 0, catalog::ox_of_agonas());
        let bear = g.add_card_to_exile(0, catalog::grizzly_bears());
        let lend = Effect::GrantMayPlay {
            what: Selector::ExactObjects(vec![bear]), duration: crabomination::card::MayPlayDuration::EndOfThisTurn,
            to_owner: false, exile_after: false, pay_own_cost: true, any_color: false,
        };
        resolve(&mut g, &lend, ox, 0);
        let v = crabomination::server::view::project(&g, 0);
        let escape = v.players[0].graveyard.iter().find(|c| c.id == ox).unwrap().escape.as_ref().map(|(c, _)| c.cmc());
        (escape, v.exile.iter().find(|c| c.id == bear).unwrap().may_play_alt_cost)
    };
    assert_eq!((shown(None), shown(Some(catalog::sphere_of_resistance()))), ((Some(2), Some(2)), (Some(3), Some(3))));
}
