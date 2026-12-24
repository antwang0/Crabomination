//! `decks::cmdr_dec23_k` — Unfinity's sticker cards, and the CR 123 rules under them.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, StickerPut, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::sticker::{DEFAULT_STICKER_SHEETS, StickerId, StickerKinds as K, sticker_kind, sticker_label};

use super::cmdr_kit::*;

/// The id of the sticker that reads `text` (an ability, "4/1", a word).
fn id_of(text: &str) -> StickerId {
    (0..DEFAULT_STICKER_SHEETS.len() as u16 * 10)
        .find(|id| sticker_label(*id).ends_with(text))
        .unwrap_or_else(|| panic!("no sticker reads {text}"))
}

fn stick(g: &mut GameState, on: CardId, text: &str) {
    g.find_card_anywhere_mut(on).unwrap().put_sticker(id_of(text), 0);
}

/// Seat 0 puts one of `kinds` on `on`, first ballot entry.
fn put(g: &mut GameState, on: CardId, kinds: K) {
    let put = StickerPut { on: Selector::This, kinds, ..Default::default() };
    resolve(g, &Effect::PutSticker(Box::new(put)), on, 0);
}

fn stuck(g: &GameState, on: CardId) -> Vec<StickerId> {
    g.find_card_anywhere(on).unwrap().stickers.iter().map(|(id, _)| *id).collect()
}

/// CR 123.3c / 107.17a — a sticker's ticket cost is paid as it goes on, and one you can't pay for can't go on. CR
/// 123.3b — nor can it go on an object you don't own.
#[test]
fn cr_123_3_ticket_costs_are_paid_by_the_owner() {
    let mut g = pod(3);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, bear, K::PT);
    assert!(stuck(&g, bear).is_empty(), "no tickets, no P/T sticker");
    g.players[0].tickets = 4;
    put(&mut g, bear, K::PT);
    // 5/3 for three beats 1/4, 5/1 and 2/3 for two; 3/6 for three beats them all.
    assert_eq!((pt(&g, bear), g.players[0].tickets), ((3, 6), 1));
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].tickets = 9;
    put(&mut g, theirs, K::ANY);
    assert!(stuck(&g, theirs).is_empty(), "CR 123.3b");
    assert_eq!(g.players[0].tickets, 9);
}

/// CR 123.8 / 613.4b / 613.7k — a P/T sticker sets power and toughness in timestamp order with the other effects that
/// do, under counters; a newer one wins. In a graveyard the card has those numbers too, and the sticker comes back
/// to the battlefield on it (CR 123.5) but not out of a hand.
#[test]
fn cr_123_8_a_pt_sticker_sets_pt_by_timestamp_and_stays_in_public_zones() {
    use crabomination::effect::{Duration, Value};
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let shrink = |to: i32| Effect::SetBasePT {
        what: Selector::This,
        power: Value::Const(to),
        toughness: Value::Const(to),
        duration: Duration::Permanent,
    };
    resolve(&mut g, &shrink(1), bear, 0);
    g.players[0].tickets = 2;
    put(&mut g, bear, K::PT);
    let set = pt(&g, bear);
    assert_ne!(set, (1, 1), "newer than the 1/1");
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert_eq!(pt(&g, bear), (set.0 + 1, set.1 + 1));
    resolve(&mut g, &shrink(7), bear, 0);
    assert_eq!(pt(&g, bear), (8, 8), "older than the 7/7");

    destroy(&mut g, bear);
    let card = g.players[0].graveyard.iter().find(|c| c.id == bear).unwrap();
    assert_eq!((card.definition.power, card.definition.toughness), set);
    let to = |dest| Effect::Move { what: Selector::This, to: dest };
    resolve(&mut g, &to(ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }), bear, 0);
    assert_eq!(pt(&g, bear), set);
    resolve(&mut g, &to(ZoneDest::Hand(PlayerRef::You)), bear, 0);
    let card = g.find_card_anywhere(bear).unwrap();
    assert_eq!((card.definition.power, card.stickers.len()), (2, 0), "CR 123.5");
}

/// CR 123.7 — each of the 96 ability stickers grants something, on the battlefield and in a graveyard, and it isn't a
/// copiable value (CR 123.1). A snapshot keeps it.
#[test]
fn cr_123_7_every_ability_sticker_grants_its_ability() {
    let count = |d: &CardDefinition| {
        d.keywords.len() + d.triggered_abilities.len() + d.activated_abilities.len() + d.static_abilities.len()
    };
    let abilities: Vec<StickerId> =
        (0..DEFAULT_STICKER_SHEETS.len() as u16 * 10).filter(|id| sticker_kind(*id) == K::ABILITY).collect();
    assert_eq!(abilities.len(), 96);
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for id in abilities {
        let mut card = g.battlefield_find(bear).unwrap().clone();
        card.put_sticker(id, 0);
        assert!(count(&card.definition) > 0, "{}", sticker_label(id));
        assert_eq!(count(&card.copiable_definition()), 0);
        let back: crabomination::card::CardInstance =
            serde_json::from_str(&serde_json::to_string(&card).unwrap()).unwrap();
        assert!(**back.definition == **card.definition, "{}: a snapshot loses it", sticker_label(id));
        assert_eq!(count(&back.copiable_definition()), 0);
        card.strip_stickers();
        assert_eq!(count(&card.definition), 0);
    }
}

/// No ability sticker's ability panics as its host attacks, connects, blocks, is activated, casts, or dies.
#[test]
fn every_ability_sticker_plays_through_a_turn() {
    for sheet in 0..DEFAULT_STICKER_SHEETS.len() as u16 {
        for slot in [6, 7] {
            let mut g = pod(3);
            let host = ready(&mut g, 0, catalog::grizzly_bears());
            ready(&mut g, 0, catalog::llanowar_elves());
            ready(&mut g, 1, catalog::grizzly_bears());
            bury(&mut g, 0, catalog::sol_ring());
            g.find_card_anywhere_mut(host).unwrap().put_sticker(sheet * 10 + slot, 0);
            cast(&mut g, catalog::sol_ring(), &[]);
            cast(&mut g, catalog::memnite(), &[]);
            assert!(attack(&mut g, host, 1), "{}", sticker_label(sheet * 10 + slot));
            combat(&mut g);
            for index in 0..g.battlefield_find(host).map_or(0, |c| c.definition.activated_abilities.len()) {
                if let Some(c) = g.battlefield_find_mut(host) {
                    c.tapped = false;
                }
                activate(&mut g, host, index, &[]);
            }
            destroy(&mut g, host);
            drain_stack(&mut g);
        }
    }
}

/// The sticker abilities that needed a primitive of their own.
#[test]
fn ability_stickers_with_their_own_arithmetic() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::grizzly_bears());
    stick(&mut g, host, "where X is the amount of generic mana in that spell's mana cost.");
    cast(&mut g, catalog::ticketomaton(), &[]);
    assert_eq!(pt(&g, host), (5, 5), "generic mana in {{3}}");
    cast(&mut g, catalog::llanowar_elves(), &[]);
    assert_eq!(pt(&g, host), (5, 5), "none in {{G}}");

    // Unhinged Beast Hunt: the same power and/or the same toughness, an opponent's only.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::grizzly_bears());
    stick(&mut g, host, "same toughness as this creature.");
    let same = ready(&mut g, 1, catalog::grizzly_bears());
    let other = ready(&mut g, 1, catalog::serra_angel());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, host, 1));
    assert_eq!([same, other, mine].map(|id| tapped(&g, id)), [true, false, false]);

    // Unique Charmed Pants: Creature — Bear is two words; Legendary Creature — Human Soldier Performer would be five.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::grizzly_bears());
    stick(&mut g, host, "card types, and subtypes it has.");
    assert!(attack(&mut g, host, 1));
    assert_eq!(pt(&g, host), (4, 2));

    // Notorious Sliver War: a Bear isn't two creature types, a Centaur Performer is.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::grizzly_bears());
    stick(&mut g, host, "two or more creature types");
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let two = ready(&mut g, 1, catalog::lineprancers());
    assert!(attack(&mut g, host, 1));
    let can = |g: &GameState, by| block(&mut g.clone(), &[(by, host)]);
    assert_eq!((can(&g, bear), can(&g, two)), (true, false), "protection (CR 702.16f)");
}

/// The "you get {TK}, then you may put a sticker" cards: tickets first, so the sticker they pay for can go on.
#[test]
fn performers_get_tickets_and_put_a_sticker() {
    let table: [(fn() -> CardDefinition, u32); 9] = [
        (catalog::aerialephant, 1),
        (catalog::carnival_carnivore, 1),
        (catalog::chicken_troupe, 1),
        (catalog::glitterflitter, 1),
        (catalog::minotaur_de_force, 1),
        (catalog::ticketomaton, 1),
        (catalog::stiltstrider, 2),
        (catalog::clandestine_chameleon, 2),
        (catalog::ambassador_blorpityblorpboop, 3),
    ];
    for (def, tickets) in table {
        let mut g = pod(2);
        g.set_sticker_sheets(0, [0, 1, 2]);
        let id = cast(&mut g, def(), &[]);
        let on = stuck(&g, id);
        assert_eq!(on.len(), 1, "{}", def().name);
        let paid = crabomination::sticker::ticket_cost(on[0]);
        assert_eq!(g.players[0].tickets, tickets - paid, "{}", def().name);
        assert_eq!(paid > 0, tickets >= 2, "{}: a sticker it could pay for", def().name);
    }
}

/// "As long as you control a stickered permanent" (CR 123.4): any kind, on anything, and an opponent's doesn't count.
#[test]
fn sticker_fans_watch_your_permanents() {
    let table: [(fn() -> CardDefinition, Keyword); 6] = [
        (catalog::big_winner, Keyword::Trample),
        (catalog::croakid_amphibonaut, Keyword::Flying),
        (catalog::grabby_tabby, Keyword::Vigilance),
        (catalog::sanguine_sipper, Keyword::Lifelink),
        (catalog::scared_stiff, Keyword::Menace),
        // The fan itself is stickered below.
        (catalog::big_winner, Keyword::Trample),
    ];
    for (def, keyword) in table {
        let mut g = pod(2);
        let fan = ready(&mut g, 0, def());
        let theirs = ready(&mut g, 1, catalog::sol_ring());
        let mine = ready(&mut g, 0, catalog::sol_ring());
        stick(&mut g, theirs, "Haste");
        assert!(!has(&g, fan, keyword.clone()), "{}", def().name);
        stick(&mut g, mine, "Eldrazi");
        assert!(has(&g, fan, keyword), "{}", def().name);
    }
}

/// Name stickers on the card itself, each counting its own thing; sheets 0-2 hold "Guacamole" (four unique vowels).
#[test]
fn name_sticker_cards_read_their_word() {
    let sheets = |g: &mut GameState| g.set_sticker_sheets(0, [0, 1, 2]);
    let mut g = pod(2);
    sheets(&mut g);
    let bird = cast(&mut g, catalog::blank_bird_gets_the_worm(), &[]);
    assert_eq!(g.battlefield_find(bird).unwrap().definition.name, "Guacamole Bird Gets the Worm");
    assert_eq!(life(&g, 0), 24);

    let mut g = pod(2);
    sheets(&mut g);
    let saurus = cast(&mut g, catalog::blank_o_saurus(), &[]);
    assert_eq!(pt(&g, saurus), (7, 7));

    let mut g = pod(2);
    sheets(&mut g);
    let wizards = cards(&g, 0);
    cast(&mut g, catalog::wizards_of_the_blank(), &[]);
    assert_eq!(cards(&g, 0), wizards + 1);

    // "When you do, up to four target creatures each get -1/-1."
    let mut g = pod(2);
    sheets(&mut g);
    let elves: Vec<_> = (0..5).map(|_| ready(&mut g, 1, catalog::llanowar_elves())).collect();
    cast(&mut g, catalog::wolf_in_blank_clothing(), &[]);
    assert_eq!(elves.iter().filter(|id| on_board(&g, **id)).count(), 1, "X is four");

    // Trespasser: +1/+0 for each name sticker on it.
    let mut g = pod(2);
    sheets(&mut g);
    let rogue = cast(&mut g, catalog::blank_trespasser(), &[]);
    assert!(activate(&mut g, rogue, 0, &[]));
    assert_eq!((pt(&g, rogue), has(&g, rogue, Keyword::Unblockable)), ((3, 1), true));
}

/// CR 123.6d — the letters on every name sticker on it are counted, whichever sticker was just put.
#[test]
fn balls_of_fire_and_splash_count_letters() {
    // "Hot Dog" has two o's.
    let mut g = pod(2);
    g.set_sticker_sheets(0, [22, 0, 2]);
    let balls = cast(&mut g, catalog::blank_balls_of_fire(), &[]);
    assert_eq!(g.battlefield_find(balls).unwrap().definition.name, "Hot Dog Balls of Fire");
    assert_eq!(life(&g, 1), 18);
    put(&mut g, balls, K::ART);
    assert_eq!(life(&g, 1), 16, "an art sticker triggers it too");

    // "Brushwagg", "Guacamole": one u each.
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 2, 4]);
    let foes = [0; 3].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    let splash = cast(&mut g, catalog::make_a_blank_splash(), &[]);
    let down = |g: &GameState| foes.iter().filter(|id| tapped(g, **id)).count();
    let us = stuck(&g, splash);
    let u = sticker_label(us[0]).matches('u').count();
    assert_eq!(down(&g), u);
}

/// Fight the _____ Fight: "when you do" — no sticker, no fight; +0/+2 a word of eight or more letters.
#[test]
fn fight_the_blank_fight_fights_when_named() {
    for named in [true, false] {
        let mut g = pod(2);
        g.set_sticker_sheets(0, [0, 1, 2]);
        let mine = ready(&mut g, 0, catalog::serra_angel());
        let theirs = ready(&mut g, 1, catalog::grizzly_bears());
        if !named {
            script(&mut g, [DecisionAnswer::Amount(99)]);
        }
        cast(&mut g, catalog::fight_the_blank_fight(), &[perm(mine)]);
        assert_eq!(on_board(&g, theirs), !named);
        assert_eq!(pt(&g, mine), if named { (4, 6) } else { (4, 4) });
    }
}

/// Last Voyage of the _____: an Aura on the creature it returned, stickers and all; it takes the creature with it.
#[test]
fn last_voyage_becomes_an_aura_on_the_creature_it_returns() {
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let voyage = cast(&mut g, catalog::last_voyage_of_the_blank(), &[]);
    let aura = g.battlefield_find(voyage).unwrap();
    assert!(aura.definition.is_aura(), "still an Aura with its sticker on");
    assert_eq!((aura.attached_to, aura.stickers.len()), (Some(bear), 1));
    assert_eq!(pt(&g, bear), (4, 2), "one word of seven letters or fewer");
    put(&mut g, voyage, K::NAME);
    assert!(g.battlefield_find(voyage).unwrap().definition.is_aura(), "a second sticker keeps it an Aura");
    destroy(&mut g, voyage);
    assert!(in_graveyard(&g, 0, bear));
}

/// Pin Collection: an ability sticker worth X tickets or less, for nothing; the equipped creature has the ability, and
/// loses it with the Equipment. Clandestine Chameleon has it too, from play and from the graveyard.
#[test]
fn cr_123_7_abilities_of_stickers_elsewhere() {
    let mut g = pod(2);
    // Sheet 22: Afflict 2 for two tickets, Flying for three.
    g.set_sticker_sheets(0, [22, 0, 1]);
    let small = hand(&mut g, 0, catalog::pin_collection());
    assert!(cast_x(&mut g, small, &[], Some(1), None));
    assert!(stuck(&g, small).is_empty(), "nothing costs one");
    g.set_sticker_sheets(0, [22, 22, 22]);
    let pin = hand(&mut g, 0, catalog::pin_collection());
    assert!(cast_x(&mut g, pin, &[], Some(3), None));
    assert_eq!((stuck(&g, pin), g.players[0].tickets), (vec![id_of("Flying")], 0));

    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    let equip = |g: &mut GameState, to| {
        flood(g, 0);
        g.perform_action(GameAction::Equip { equipment: pin, target: to }).unwrap();
        drain_stack(g);
    };
    equip(&mut g, bear);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Flying)), ((3, 3), true));
    equip(&mut g, elves);
    assert_eq!((has(&g, bear, Keyword::Flying), has(&g, elves, Keyword::Flying)), (false, true));

    g.players[0].tickets = 0;
    let chameleon = ready(&mut g, 0, catalog::clandestine_chameleon());
    g.check_state_based_actions();
    assert!(has(&g, chameleon, Keyword::Flying));
    destroy(&mut g, pin);
    assert_eq!((has(&g, elves, Keyword::Flying), has(&g, chameleon, Keyword::Flying)), (false, true), "from the graveyard");
    let ctx = EffectContext::for_ability(pin, 0, None);
    g.resolve_effect(&Effect::Move { what: Selector::This, to: ZoneDest::Exile }, &ctx).unwrap();
    g.check_state_based_actions();
    assert!(!has(&g, chameleon, Keyword::Flying), "not from exile");
}

/// CR 702.33h — sticker kicker {1}: paid, the spell is kicked, you get {TK}, and a sticker may go on the spell and
/// stay on the creature. A noncreature spell hasn't got it.
#[test]
fn cr_702_33h_wicker_picker_gives_sticker_kicker() {
    use crabomination::card::GRANTED_STICKER_KICKER_OPTION;
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    ready(&mut g, 0, catalog::wicker_picker());
    let kick = |g: &mut GameState, def: CardDefinition| {
        let id = hand(g, 0, def);
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1);
        let ok = g.perform_action(GameAction::CastSpellKickers {
            card_id: id,
            kickers: vec![GRANTED_STICKER_KICKER_OPTION],
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        (id, ok.is_ok())
    };
    let (elves, ok) = kick(&mut g, catalog::llanowar_elves());
    assert!(ok);
    assert_eq!(g.players[0].mana_pool.total(), 0, "{{G}} and {{1}}");
    drain_stack(&mut g);
    assert_eq!((g.players[0].tickets, stuck(&g, elves).len(), on_board(&g, elves)), (1, 1, true));
}

/// "Whenever you place a sticker": an art sticker counts for more.
#[test]
fn placing_a_sticker_triggers() {
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    ready(&mut g, 0, catalog::goblin_airbrusher());
    let champion = ready(&mut g, 0, catalog::wee_champion());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let pie = bury(&mut g, 0, catalog::a_good_day_to_pie());
    let entry = bury(&mut g, 0, catalog::unlawful_entry());
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(0), yes(), yes()]);
    put(&mut g, bear, K::NAME);
    assert_eq!((tokens(&g, 0).len(), pt(&g, champion)), (1, (1, 2)));
    assert!(in_hand(&g, 0, pie) && !in_hand(&g, 0, entry));
    script(&mut g, [DecisionAnswer::Amount(0), yes(), yes()]);
    put(&mut g, bear, K::ART);
    assert_eq!((tokens(&g, 0).len(), pt(&g, champion)), (3, (2, 3)));
    assert_eq!(count(&g, champion, CounterType::PlusOnePlusOne), 1);
    assert!(in_hand(&g, 0, entry));

    let tusk = ready(&mut g, 0, catalog::tusk_and_whiskers());
    g.players[0].tickets = 2;
    put(&mut g, bear, K::ABILITY);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 1);
    assert_eq!(count(&g, tusk, CounterType::PlusOnePlusOne), 0);
}

/// Roxi's power counts art stickers in play and in your graveyard; Blorpityblorpboop's P/T is the printed stickers'.
#[test]
fn legends_that_count_stickers() {
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let roxi = cast(&mut g, catalog::roxi_publicist_to_the_stars(), &[]);
    let placed: usize = g.battlefield.iter().map(|c| c.stickers.len()).sum();
    assert_eq!(placed, 2, "distributed among one or two");
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let before = pt(&g, roxi).0;
    put(&mut g, bear, K::ART);
    assert_eq!(pt(&g, roxi), (before + 1, 4));

    let mut g = pod(2);
    let boop = ready(&mut g, 0, catalog::ambassador_blorpityblorpboop());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    stick(&mut g, ring, "4/1");
    stick(&mut g, bear, "10/10");
    script(&mut g, [yes()]);
    begin(&mut g, 1, TurnStep::BeginCombat);
    assert_eq!(pt(&g, boop), (14, 11), "CR 123.8a: on a Sol Ring too");
}

/// Scampire stickers a creature card in the graveyard and brings a stickered one back until the end step.
#[test]
fn scampire_raises_a_stickered_card() {
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    let scampire = cast(&mut g, catalog::scampire(), &[]);
    let (with, without) = if stuck(&g, bear).is_empty() { (angel, bear) } else { (bear, angel) };
    assert_eq!(stuck(&g, with).len(), 1);
    assert!(!activate(&mut g, scampire, 0, &[perm(without)]), "no sticker on it");
    assert!(activate(&mut g, scampire, 0, &[perm(with)]));
    assert!(on_board(&g, with) && has(&g, with, Keyword::Haste) && stuck(&g, with).len() == 1);
    end_step(&mut g, 0);
    assert!(exiled(&g, with));
}

/// The rest, each its own line: activations that want a stickered creature, tickets without a sticker, and a
/// Vehicle's letters.
#[test]
fn stickered_targets_and_the_rest() {
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let sheep = ready(&mut g, 0, catalog::baaallerina());
    let seraph = ready(&mut g, 0, catalog::sword_swallowing_seraph());
    let dancer = ready(&mut g, 0, catalog::proficient_pyrodancer());
    let line = ready(&mut g, 0, catalog::lineprancers());
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    for id in [sheep, seraph, dancer] {
        assert!(!activate(&mut g.clone(), id, 0, &[perm(bear)]), "the bear has no sticker");
    }
    stick(&mut g, bear, "Eldrazi");
    assert!(activate(&mut g, sheep, 0, &[perm(bear)]) && has(&g, bear, Keyword::Flying));
    assert!(activate(&mut g, seraph, 0, &[perm(bear)]));
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 1);
    assert!(!activate(&mut g.clone(), dancer, 0, &[perm(bear)]), "a name isn't art");
    put(&mut g, bear, K::ART);
    assert!(activate(&mut g, dancer, 0, &[perm(bear)]) && has(&g, bear, Keyword::Menace));
    assert!(!activate(&mut g.clone(), line, 0, &[perm(foe), perm(bear)]));
    stick(&mut g, bear, "4/1");
    assert!(activate(&mut g, line, 0, &[perm(foe), perm(bear)]));

    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let wall = ready(&mut g, 0, catalog::prize_wall());
    assert!(activate(&mut g, wall, 0, &[]));
    assert_eq!(g.players[0].tickets, 1);
    let goat = ready(&mut g, 0, catalog::park_bleater());
    enters(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 1, catalog::grizzly_bears());
    assert_eq!(g.players[0].tickets, 2, "a creature you own");
    assert!(activate(&mut g, goat, 0, &[]));
    assert_eq!(g.battlefield.iter().map(|c| c.stickers.len()).sum::<usize>(), 1);
    let robo = ready(&mut g, 0, catalog::robo_pinata());
    let had = g.players[0].tickets;
    destroy(&mut g, robo);
    assert_eq!(g.players[0].tickets, had + 2);

    // Finishing Move's sticker goes on before the punch.
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::finishing_move(), &[perm(mine), perm(angel)]);
    let power = pt(&g, mine).0;
    assert_eq!((g.players[0].tickets, on_board(&g, angel)), (0, power < 4));

    // "Trendy", "Tightrope": T begins two.
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let ship = ready(&mut g, 0, catalog::blank_rocketship());
    stick(&mut g, ship, "Trendy");
    stick(&mut g, ship, "Tightrope");
    resolve(&mut g, &Effect::PumpPerStickerLetter { what: Selector::This }, ship, 0);
    let c = g.computed_permanent(ship).unwrap();
    assert_eq!((c.power, c.toughness), (4, 5));
    let ship = cast(&mut g, catalog::blank_rocketship(), &[]);
    assert_eq!(stuck(&g, ship).len(), 2, "up to two");
}

/// Bioluminary connects; Costume Shop is visited.
#[test]
fn stickers_from_combat_and_from_an_attraction() {
    let mut g = pod(2);
    g.set_sticker_sheets(0, [0, 1, 2]);
    let glow = ready(&mut g, 0, catalog::bioluminary());
    assert!(attack(&mut g, glow, 1));
    combat(&mut g);
    assert_eq!(stuck(&g, glow).len(), 1);
    let visit = catalog::costume_shop().triggered_abilities[0].effect.clone();
    let shop = ready(&mut g, 0, catalog::costume_shop());
    resolve(&mut g, &visit, shop, 0);
    assert_eq!(g.battlefield.iter().map(|c| c.stickers.len()).sum::<usize>(), 2);
}
