//! `decks::unknown_event_{a,b,c,d}` — the Unknown Event's playtest cards.

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword, LandType, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn library(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_library(seat, def);
    let at = g.players[seat].library.iter().position(|c| c.id == id).unwrap();
    let card = g.players[seat].library.remove(at);
    g.players[seat].library.insert(0, card);
    id
}

/// `def` waits in seat 0's command zone as a commander.
fn commander(g: &mut GameState, def: crabomination::card::CardDefinition) {
    g.seat_commanders(0, vec![def]);
}

fn find(g: &GameState, name: &str) -> CardId {
    g.battlefield.iter().find(|c| c.definition.name == name).unwrap_or_else(|| panic!("no {name}")).id
}

fn is(g: &GameState, id: CardId, kind: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&kind)
}

fn put(g: &mut GameState, id: CardId, kind: CounterType, n: u32) {
    g.battlefield_find_mut(id).unwrap().add_counters(kind, n);
}

/// Seat 0's cast of `def` with those modes.
fn cast_modes(g: &mut GameState, def: crabomination::card::CardDefinition, modes: &[u8]) {
    let card_id = hand(g, 0, def);
    flood(g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id,
        spree_modes: modes.to_vec(),
        target: None,
        additional_targets: vec![],
        x_value: None,
    })
    .unwrap();
    drain_stack(g);
}

fn foods(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == "Food").count()
}

/// Seat 0's `attacker` hits seat 1 unblocked.
fn hit(g: &mut GameState, attacker: CardId) {
    assert!(attack(g, attacker, 1));
    combat(g);
    drain_stack(g);
}

/// Anthems over a type of creature: who gets the bonus, and who doesn't.
#[test]
fn unknown_event_lords() {
    type Def = fn() -> crabomination::card::CardDefinition;
    let rows: [(Def, Def, (i32, i32)); 6] = [
        (catalog::the_queen_of_wolves, catalog::garruks_lost_wolf, (3, 3)),
        (catalog::the_paradise_bird, catalog::birds_of_paradise, (1, 2)),
        (catalog::the_ash_lizard, catalog::seedguide_ash, (6, 6)),
        (catalog::the_scholar_of_seas, catalog::lord_of_atlanta, (3, 3)),
        (catalog::lord_of_atlanta, catalog::magic_designer, (3, 3)),
        (catalog::margle_cousin_of_yargle, catalog::grizzly_bears, (4, 4)),
    ];
    for (lord, member, size) in rows {
        let mut g = pod(2);
        let lord = ready(&mut g, 0, lord());
        let own = pt(&g, lord);
        let member = ready(&mut g, 0, member());
        assert_eq!(pt(&g, member), size, "{}", g.battlefield_find(lord).unwrap().definition.name);
        let _ = own;
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::margle_cousin_of_yargle());
    let bird = ready(&mut g, 0, catalog::birds_of_paradise());
    assert!(!has(&g, bird, Keyword::Flying), "it loses all abilities");
}

/// "A token that's a copy of one of the following, chosen at random."
#[test]
fn unknown_event_random_tokens() {
    let ashes = ["Ash Zealot", "Bog-Strider Ash", "Grotag Thrasher", "Seedguide Ash", "Unstoppable Ash", "Viashino Warrior"];
    let mut g = pod(2);
    let lizard = ready(&mut g, 0, catalog::the_ash_lizard());
    attack(&mut g, lizard, 1);
    assert_eq!(ashes.iter().map(|n| named(&g, n)).sum::<usize>(), 1);

    let mut g = pod(2);
    enters(&mut g, 0, catalog::the_wise_sable());
    assert_eq!(tokens(&g, 0).len(), 1);

    let mut g = pod(2);
    let queen = ready(&mut g, 0, catalog::the_crab_queen());
    attack(&mut g, queen, 1);
    assert_eq!(tokens(&g, 0).len(), 1);

    let mut g = pod(2);
    let form = ready(&mut g, 0, catalog::form_of_the_stax_player());
    let mine = ready(&mut g, 0, catalog::ghostly_prison());
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
    destroy(&mut g, form);
    assert!(tokens(&g, 0).is_empty() && on_board(&g, mine), "only what it made goes");
}

/// The Queen's random Wolf arrives tapped and attacking.
#[test]
fn the_queen_of_wolves_calls_a_wolf() {
    some_stream(|g| {
        let queen = ready(g, 0, catalog::the_queen_of_wolves());
        attack(g, queen, 1);
        let pack = tokens(g, 0);
        pack.iter().any(|&t| {
            tapped(g, t)
                && g.attacking.iter().any(|a| a.attacker == t)
                && g.computed_permanent(t).unwrap().subtypes().creature_types.contains(&CreatureType::Wolf)
        })
    });
}

/// It draws for five mana or three words, and not for less.
#[test]
fn the_karfell_rocker_likes_it_loud() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_karfell_rocker());
    let mut drawn = |def| {
        let before = cards(&g, 0);
        cast(&mut g, def, &[]);
        cards(&g, 0) - before
    };
    assert_eq!(drawn(catalog::grizzly_bears()), 0);
    assert_eq!(drawn(catalog::the_knight_of_weeks()), 1);
    assert_eq!(drawn(catalog::craw_wurm()), 1);
}

/// One Gold, so X is one: a card, a life and a point each.
#[test]
fn the_ice_dancer_scores() {
    let mut g = pod(3);
    let dancer = ready(&mut g, 0, catalog::the_ice_dancer());
    let before = cards(&g, 0);
    hit(&mut g, dancer);
    assert_eq!(named(&g, "Gold"), 1);
    assert_eq!((cards(&g, 0) - before, life(&g, 0), life(&g, 1), life(&g, 2)), (1, 21, 17, 19));
    let gold = find(&g, "Gold");
    assert!(activate(&mut g, gold, 0, &[]) && named(&g, "Gold") == 0);
}

#[test]
fn the_herald_of_numot_heralds() {
    let mut g = pod(2);
    let herald = ready(&mut g, 0, catalog::the_herald_of_numot());
    hit(&mut g, herald);
    let sent = g.players[0].library.iter().filter(|c| c.definition.name == "Numot, the Devastator").count();
    assert_eq!(sent, 2, "double strike");
    let one = enters(&mut g, 0, catalog::numot_the_devastator());
    let two = enters(&mut g, 0, catalog::numot_the_devastator());
    assert!(on_board(&g, one) && on_board(&g, two) && has(&g, two, Keyword::Haste));
}

/// Never a Mox already out; the tenth makes a Mox Lotus.
#[test]
fn the_mox_painter_finishes_the_set() {
    let mut g = pod(2);
    let painter = ready(&mut g, 0, catalog::the_mox_painter());
    // A Mox Diamond may be declined its land, so one is out already.
    ready(&mut g, 0, catalog::mox_diamond());
    for k in 1..=9 {
        assert!(activate(&mut g, painter, 0, &[]));
        assert_eq!(tokens(&g, 0).len(), if k == 9 { 10 } else { k }, "{k}");
        assert!(activate(&mut g, painter, 1, &[]) && !tapped(&g, painter));
    }
    assert_eq!(named(&g, "Mox Lotus"), 1);
}

#[test]
fn unknown_event_demonstrations() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_sixth_seraph());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::sol_ring(), &[]);
    assert_eq!(named(&g, "Sol Ring"), 3, "the spell, your copy and theirs");

    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Bool(false), DecisionAnswer::Mode(1)]);
    cast(&mut g, catalog::may_the_mana_be_with_you(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn the_keeper_of_four_scythes_arms_the_team() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::the_keeper_of_four_scythes());
    assert_eq!(named(&g, "Scythe"), 4);
    let scythe = find(&g, "Scythe");
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: scythe, target: bear }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (4, 4));
}

#[test]
fn unknown_event_equipment_tokens() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::the_covert_blue_mage());
    enters(&mut g, 0, catalog::the_keeper_of_the_yellow_hat());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for tool in ["Covert Sunglasses", "Yellow Hat"] {
        let tool = find(&g, tool);
        flood(&mut g, 0);
        g.perform_action(GameAction::Equip { equipment: tool, target: bear }).unwrap();
        drain_stack(&mut g);
    }
    assert!(pt(&g, bear) == (6, 6) && has(&g, bear, Keyword::Unblockable) && has(&g, bear, Keyword::Lifelink));
    assert!(!legal(&g, catalog::the_keeper_of_the_yellow_hat(), &[]), "not in your first seven turns");
}

/// The fifth snake strikes; "strike hard" grows them all.
#[test]
fn the_cobra_king_strikes_hard() {
    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::the_cobra_king());
    for turn in 0..3 {
        upkeep(&mut g, turn % 2);
    }
    assert_eq!((named(&g, "Cobra Coil"), pt(&g, king)), (3, (5, 2)));
    script(&mut g, [DecisionAnswer::Mode(1)]);
    upkeep(&mut g, 1);
    assert_eq!((named(&g, "Cobra Coil"), pt(&g, king)), (4, (6, 3)));
}

/// "Whenever it next becomes tapped this turn, untap it": once.
#[test]
fn the_caffeinated_runner_shares_a_snack() {
    let mut g = pod(2);
    let runner = enters(&mut g, 0, catalog::the_caffeinated_runner());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let food = find(&g, "Food");
    script(&mut g, [DecisionAnswer::Cards(vec![food])]);
    assert!(activate(&mut g, runner, 0, &[perm(elf)]) && foods(&g, 0) == 0);
    assert!(activate(&mut g, elf, 0, &[]) && !tapped(&g, elf));
    assert!(activate(&mut g, elf, 0, &[]) && tapped(&g, elf));
}

/// Eight taps of the bus or a Gamer drain for 1 and start the clock again.
#[test]
fn the_bus_runner_keeps_time() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::the_bus_runner());
    let bus = find(&g, "Desert Vehicle");
    assert_eq!(count(&g, bus, CounterType::Hour), 8);
    assert!(is(&g, bus, CardType::Land) && !is(&g, bus, CardType::Creature));
    for _ in 0..8 {
        assert!(activate(&mut g, bus, 0, &[]));
        g.battlefield_find_mut(bus).unwrap().tapped = false;
    }
    assert_eq!((life(&g, 0), life(&g, 1), count(&g, bus, CounterType::Hour)), (21, 19, 8));
}

#[test]
fn the_master_of_cuisine_serves() {
    let mut g = pod(2);
    let chef = ready(&mut g, 0, catalog::the_master_of_cuisine());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    attack(&mut g, chef, 1);
    assert_eq!(foods(&g, 0), 1);
    script(&mut g, [DecisionAnswer::Mode(2), DecisionAnswer::Target(perm(bear))]);
    let food = find(&g, "Food");
    assert!(activate(&mut g, food, 0, &[]));
    assert!(tapped(&g, bear), "a Pizza");
}

/// Cosplay or science, chosen as it enters.
#[test]
fn the_marvelous_scientist_chooses() {
    for (mode, size, foe) in [(0, (6, 6), 20), (1, (2, 2), 18)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Mode(mode)]);
        let doctor = cast(&mut g, catalog::the_marvelous_scientist(), &[]);
        cast(&mut g, catalog::craw_wurm(), &[]);
        assert_eq!(pt(&g, doctor), size);
        cast(&mut g, catalog::divination(), &[]);
        assert_eq!(life(&g, 1), foe);
    }
}

/// A Cat from the top six, or a Lurrus; either way tapped and attacking.
#[test]
fn the_joiner_of_cats_joins() {
    for cat in [true, false] {
        let mut g = pod(2);
        let joiner = ready(&mut g, 0, catalog::the_joiner_of_cats());
        let found = cat.then(|| library(&mut g, 0, catalog::savannah_lions()));
        if let Some(id) = found {
            script(&mut g, [DecisionAnswer::Cards(vec![id])]);
        }
        attack(&mut g, joiner, 1);
        assert_eq!(named(&g, "Lurrus of the Dream-Den"), usize::from(!cat));
        let joined = found.unwrap_or_else(|| find(&g, "Lurrus of the Dream-Den"));
        assert!(tapped(&g, joined) && g.attacking.iter().any(|a| a.attacker == joined));
    }
}

#[test]
fn the_disciple_of_vess_finds_a_liliana() {
    let mut g = pod(2);
    let disciple = ready(&mut g, 0, catalog::the_disciple_of_vess());
    attack(&mut g, disciple, 1);
    let found = tokens(&g, 0);
    assert_eq!(found.len(), 1);
    assert!(g.battlefield_find(found[0]).unwrap().definition.name.starts_with("Liliana"));
}

/// Tarmogoyf's numbers, and a copy cast on the way in.
#[test]
fn the_duke_of_midrange_plays_fair() {
    let mut g = pod(2);
    bury(&mut g, 1, catalog::sol_ring());
    bury(&mut g, 0, catalog::grizzly_bears());
    let duke = ready(&mut g, 0, catalog::the_duke_of_midrange());
    assert_eq!(pt(&g, duke), (2, 3));
    let theirs = hand(&mut g, 1, catalog::craw_wurm());
    enters(&mut g, 0, catalog::the_duke_of_midrange());
    assert!(in_graveyard(&g, 1, theirs) || life(&g, 1) == 17, "Thoughtseize or a Bolt");
}

#[test]
fn unknown_event_name_counters() {
    let mut g = pod(2);
    let finder = ready(&mut g, 0, catalog::the_urza_finder());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::urzas_mine());
    }
    ready(&mut g, 0, catalog::urzas_tower());
    assert_eq!(pt(&g, finder), (3, 3), "itself, a Mine and a Tower");

    let mut g = pod(2);
    let maro = cast(&mut g, catalog::the_water_maro(), &[]);
    assert_eq!(named(&g, "The Water Maro"), 2);
    assert_eq!(pt(&g, maro), (2, 2), "the token is one, the Maro the other");
    let twin = tokens(&g, 0)[0];
    assert!(!g.battlefield_find(twin).unwrap().definition.is_legendary());
}

/// Syr Acha's meal doubles the turn's draws, each of them a counter.
#[test]
fn the_value_knight_gets_value() {
    let mut g = pod(2);
    let knight = enters(&mut g, 0, catalog::the_value_knight());
    let acha = find(&g, "Syr Acha");
    g.clear_sickness(acha);
    assert!(activate(&mut g, acha, 0, &[]) && life(&g, 0) == 23);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(count(&g, knight, CounterType::PlusOnePlusOne), 4);
}

#[test]
fn the_spike_cactus_shares_its_spikes() {
    let mut g = pod(2);
    let cactus = cast(&mut g, catalog::the_spike_cactus(), &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, cactus), (3, 3));
    assert!(activate(&mut g, cactus, 0, &[perm(bear)]));
    assert_eq!((pt(&g, cactus), pt(&g, bear)), ((2, 2), (3, 3)));
}

#[test]
fn the_knight_of_weeks_grows_on_the_seventh_day() {
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::the_knight_of_weeks());
    enters(&mut g, 0, catalog::the_value_knight());
    assert_eq!(count(&g, knight, CounterType::Day), 2, "the Knight and Syr Acha");
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((count(&g, knight, CounterType::Day), pt(&g, knight)), (3, (1, 1)));
    put(&mut g, knight, CounterType::Day, 4);
    assert_eq!(pt(&g, knight), (8, 8));
}

/// What it steals it may cast, and what it doesn't own it copies.
#[test]
fn the_magic_bandit_copies_the_loot() {
    let mut g = pod(2);
    let bandit = ready(&mut g, 0, catalog::the_magic_bandit());
    let loot = library(&mut g, 1, catalog::divination());
    hit(&mut g, bandit);
    assert!(exiled(&g, loot));
    let before = cards(&g, 0);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: loot,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0) - before, 4, "Divination and its copy");
}

/// Gravy on one permanent a player, doubled down by the proliferate; what dies glows.
#[test]
fn the_radioactive_gravymaker_pours() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(theirs))]);
    enters(&mut g, 0, catalog::the_radioactive_gravymaker());
    let gravy = count(&g, theirs, CounterType::Gravy);
    assert!(gravy >= 1);
    destroy(&mut g, theirs);
    assert_eq!(g.players[1].rad_counters, gravy);
}

#[test]
fn the_gunky_runner_clogs_libraries() {
    let gunk = |g: &GameState| g.players[1].library.iter().filter(|c| c.definition.name == "Gunk").count();
    let mut g = pod(2);
    enters(&mut g, 0, catalog::the_gunky_runner());
    assert_eq!(gunk(&g), 3);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(gunk(&g), 6);
}

/// Playtest cards, by the list: a discount, a card, a dig.
#[test]
fn playtest_cards_matter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rinta_cousin_of_sitka());
    ready(&mut g, 0, catalog::stika_playtestress());
    let before = cards(&g, 0);
    cast(&mut g, catalog::demon_detective(), &[]);
    cast(&mut g, catalog::demon_detective(), &[]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(cards(&g, 0) - before, 3, "Rinta twice, Stika once a turn");

    let mut g = pod(2);
    let deep = library(&mut g, 0, catalog::demon_detective());
    script(&mut g, [DecisionAnswer::Cards(vec![deep])]);
    enters(&mut g, 0, catalog::magic_designer());
    assert!(in_hand(&g, 0, deep));

    let mut g = pod(2);
    let deep = library(&mut g, 0, catalog::the_knight_of_weeks());
    script(&mut g, [DecisionAnswer::Cards(vec![deep])]);
    enters(&mut g, 0, catalog::the_unknown_wizard());
    assert!(on_board(&g, deep));
}

/// Prepared by a legend's hit, it offers Cut.
#[test]
fn strixhaven_film_student_prepares() {
    let mut g = pod(2);
    let student = ready(&mut g, 0, catalog::strixhaven_film_student());
    let legend = ready(&mut g, 0, catalog::the_knight_of_weeks());
    hit(&mut g, legend);
    assert_eq!(count(&g, student, CounterType::Prepared), 1);
}

/// The Food goes off after two of its owner's upkeeps.
#[test]
fn shroomsday_spoils_the_feast() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::shroomsday_feast_spoiler());
    upkeep(&mut g, 1);
    assert_eq!((foods(&g, 0), foods(&g, 1)), (0, 1), "the player whose upkeep it is");
    for _ in 0..2 {
        until(&mut g, 0, TurnStep::PostCombatMain);
        until(&mut g, 1, TurnStep::PostCombatMain);
    }
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (17, 2));
    assert!(pt(&g, host).0 >= 6);
}

#[test]
fn tarelily_loves_a_dwarf() {
    let mut g = pod(2);
    let archer = ready(&mut g, 0, catalog::tarelily_lovestruck_archer());
    script(&mut g, [yes()]);
    let dwarf = enters(&mut g, 0, catalog::norin_and_feldon());
    let paired = g.battlefield_find(archer).unwrap().soulbond_partner == Some(dwarf);
    assert!(paired && has(&g, dwarf, Keyword::Reach) && !has(&g, archer, Keyword::Lifelink));
}

#[test]
fn emerin_leads_the_flock() {
    let mut g = pod(2);
    let emerin = ready(&mut g, 0, catalog::emerin_shivan_angel());
    let whelp = ready(&mut g, 0, catalog::genevieve_conniving_dragon());
    assert!(has(&g, whelp, Keyword::Lifelink) && has(&g, emerin, Keyword::Flying));
    assert!(activate(&mut g, whelp, 0, &[]), "granted firebreathing");
    assert_eq!(pt(&g, whelp), (6, 5));
}

#[test]
fn drop_bear_drops() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forest());
    ready(&mut g, 0, catalog::grizzly_bears());
    let prey = ready(&mut g, 1, catalog::llanowar_elves());
    let bear = cast(&mut g, catalog::drop_bear(), &[]);
    assert_eq!(pt(&g, bear), (3, 3));
    let _ = prey;
}

/// Four -1/-1 counters land; attacking sheds them for Insects.
#[test]
fn auntie_ant_multiblights() {
    let mut g = pod(2);
    let ant = enters(&mut g, 0, catalog::auntie_ant_ant_auntie());
    assert_eq!(count(&g, ant, CounterType::MinusOneMinusOne), 4);
    g.clear_sickness(ant);
    attack(&mut g, ant, 1);
    assert_eq!((named(&g, "Insect"), count(&g, ant, CounterType::MinusOneMinusOne)), (1, 3));
}

#[test]
fn brave_falconhawk_plays_ball() {
    let mut g = pod(2);
    let hawk = enters(&mut g, 0, catalog::brave_falconhawk());
    let ball = find(&g, "Contested Game Ball");
    put(&mut g, ball, CounterType::Point, 3);
    g.clear_sickness(hawk);
    attack(&mut g, hawk, 1);
    assert_eq!(pt(&g, hawk), (6, 6));
}

#[test]
fn lander_rizzi_lands_landers() {
    let mut g = pod(2);
    let rizzi = hand(&mut g, 0, catalog::lander_rizzi());
    assert!(cast_x(&mut g, rizzi, &[], Some(2), None));
    assert_eq!((named(&g, "Lander"), count(&g, rizzi, CounterType::PlusOnePlusOne)), (2, 3), "itself and two more");
}

#[test]
fn rideable_mantis_minds_its_rider() {
    let mut g = pod(2);
    let mantis = ready(&mut g, 0, catalog::rideable_mantis());
    let rider = ready(&mut g, 0, catalog::the_karfell_rocker());
    g.perform_action(GameAction::Saddle { mount: mantis, creatures: vec![rider] }).unwrap();
    drain_stack(&mut g);
    attack(&mut g, mantis, 1);
    assert!(has(&g, mantis, Keyword::Flying) && !has(&g, mantis, Keyword::Trample) && tapped(&g, mantis));
}

/// Black mana, a deathtouch counter.
#[test]
fn red_and_black_legac_wears_its_mana() {
    let mut g = pod(2);
    let lizard = hand(&mut g, 0, catalog::red_and_black_legac());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastSpell { card_id: lizard, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert!(has(&g, lizard, Keyword::Deathtouch) && !has(&g, lizard, Keyword::FirstStrike));
}

/// Four different treats, the last starting it over.
#[test]
fn magicconsecrated_sphinx_goes_to_a_con() {
    let mut g = pod(2);
    let sphinx = ready(&mut g, 0, catalog::magicconsecrated_sphinx());
    script(&mut g, (0..4).map(DecisionAnswer::Mode).collect::<Vec<_>>());
    let four = crabomination::effect::shortcut::draw(4);
    resolve(&mut g, &four, sphinx, 1);
    assert_eq!((named(&g, "Gamer"), named(&g, "Clue"), named(&g, "Treasure")), (1, 1, 1));
    assert!(on_board(&g, sphinx));
}

#[test]
fn genevieve_rolls_the_party_die() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::genevieve_conniving_dragon());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(named(&g, "Treasure"), 0, "no party, no die");
    ready(&mut g, 0, catalog::the_magic_bandit());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!((1..=4).contains(&named(&g, "Treasure")));
}

#[test]
fn rankle_pranks_everyone() {
    let mut g = pod(3);
    let rankle = ready(&mut g, 0, catalog::rankle_master_of_pranksters());
    hit(&mut g, rankle);
    let each: Vec<usize> = (0..3).map(|seat| tokens(&g, seat).len()).collect();
    assert_eq!(each, [1, 1, 1]);
}

/// The new Dwarf throws too.
#[test]
fn princess_snowfall_whistles() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::princess_snowfall());
    assert_eq!((named(&g, "Seven Dwarves"), life(&g, 0), life(&g, 1)), (1, 20, 19));
}

#[test]
fn slobad_rebuilds_bosh() {
    let mut g = pod(2);
    let slobad = ready(&mut g, 0, catalog::slobad_actually_just_fine());
    for _ in 0..3 {
        let junk = ready(&mut g, 0, catalog::ornithopter());
        script(&mut g, [DecisionAnswer::Cards(vec![junk])]);
        assert!(activate(&mut g, slobad, 0, &[]));
        g.battlefield_find_mut(slobad).unwrap().tapped = false;
    }
    assert!(activate(&mut g, slobad, 1, &[]) && named(&g, "Bosh, Iron Golem") == 1);
}

/// The copy is an artifact, hasty, and gone at the next spell.
#[test]
fn norin_and_feldon_raise_a_coward() {
    let mut g = pod(2);
    let pair = ready(&mut g, 0, catalog::norin_and_feldon());
    let dead = bury(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, pair, 0, &[perm(dead)]));
    let wurm = tokens(&g, 0)[0];
    assert!(is(&g, wurm, CardType::Artifact) && has(&g, wurm, Keyword::Haste));
    cast(&mut g, catalog::divination(), &[]);
    assert!(!on_board(&g, wurm));
}

/// No commander is ever secret here, so every "revealed" clause holds.
#[test]
fn the_detectives_know_everyone() {
    let mut g = pod(2);
    let growing = ready(&mut g, 0, catalog::growing_detective());
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, growing), (4, 4));
    g.step = TurnStep::PreCombatMain;
    let educated = ready(&mut g, 0, catalog::educated_detective());
    let before = cards(&g, 0);
    assert!(activate(&mut g, educated, 0, &[]) && cards(&g, 0) == before + 1);
    let bug = enters(&mut g, 0, catalog::illuminating_detective());
    assert!(has(&g, bug, Keyword::Flying));
    let bull = ready(&mut g, 0, catalog::aggressive_detective());
    attack(&mut g, bull, 1);
    assert_eq!(life(&g, 1), 18);
}

/// Animated, Chef and Huntsman Roles, each on its host.
#[test]
fn unknown_event_roles() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Target(perm(ring))]);
    enters(&mut g, 0, catalog::wistful_puppeteer());
    assert!(pt(&g, ring) == (4, 4) && is(&g, ring, CardType::Artifact) && is(&g, ring, CardType::Creature));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    enters(&mut g, 0, catalog::ratatwotwo());
    assert_eq!(pt(&g, bear), (3, 3));
    attack(&mut g, bear, 1);
    assert_eq!((pt(&g, bear), foods(&g, 0)), ((5, 5), 1));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    enters(&mut g, 0, catalog::garruks_lost_wolf());
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(activate(&mut g, bear, 0, &[]) && tapped(&g, bear));
}

#[test]
fn cinnamon_knights_a_food() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cinnamon_seasoned_steed());
    let bag = ready(&mut g, 0, catalog::bag_of_stroopwafels());
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(is(&g, bag, CardType::Creature) && has(&g, bag, Keyword::Horsemanship));
    assert_eq!(pt(&g, bag), (1, 1));
}

/// Mono eminence works from the command zone, and only for one color.
#[test]
fn mono_eminence_needs_one_color() {
    for (partner, mono) in [(None, true), (Some(catalog::sagrada_familiar()), true), (Some(catalog::the_scholar_of_seas()), false)] {
        let mut g = pod(2);
        for def in [Some(catalog::mzed_mercenary_leader()), partner].into_iter().flatten() {
            commander(&mut g, def);
        }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert_eq!(has(&g, bear, Keyword::Haste), mono);
    }
}

/// A commander spell brings a window for each of its colors.
#[test]
fn sagrada_familiar_glazes() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sagrada_familiar());
    let boss = hand(&mut g, 0, catalog::the_scholar_of_seas());
    g.players[0].commanders.push(boss);
    assert!(cast_x(&mut g, boss, &[], None, None));
    assert_eq!(named(&g, "Stained Glass"), 3);
}

#[test]
fn myojin_and_grim_betrayal() {
    let mut g = pod(2);
    let myojin = cast(&mut g, catalog::myojin_of_nights_reach_and_grim_betrayal(), &[]);
    assert!(has(&g, myojin, Keyword::Indestructible));
    let held = hand(&mut g, 1, catalog::craw_wurm());
    let old = bury(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, myojin, 0, &[]));
    assert!(on_board(&g, held) && in_graveyard(&g, 1, old), "only what was binned this turn");
    assert!(!has(&g, myojin, Keyword::Indestructible));
}

#[test]
fn kylem_all_star_glitters() {
    let mut g = pod(2);
    let star = enters(&mut g, 0, catalog::kylem_all_star());
    let aura = find(&g, "All That Glitters");
    assert!(is(&g, aura, CardType::Artifact));
    assert_eq!(pt(&g, star), (3, 3), "one permanent, counted once");
    assert!(activate(&mut g, aura, 0, &[]) && !on_board(&g, aura));
}

#[test]
fn koma_and_toski_coil() {
    let mut g = pod(2);
    let koma = ready(&mut g, 0, catalog::koma_and_toski_compleated());
    upkeep(&mut g, 1);
    let coil = find(&g, "Toski's Coil");
    script(&mut g, [DecisionAnswer::Cards(vec![coil])]);
    assert!(activate_x(&mut g, koma, 0, &[], None, Some(1)));
    assert!(has(&g, koma, Keyword::Indestructible) && !on_board(&g, coil));
}

#[test]
fn gerrard_and_hanna_salvage() {
    let mut g = pod(2);
    let pair = ready(&mut g, 0, catalog::gerrard_and_hanna());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    for _ in 0..3 {
        hand(&mut g, 1, catalog::island());
    }
    attack(&mut g, pair, 1);
    assert_eq!(life(&g, 0), 23);
    assert!(in_hand(&g, 0, ring));
}

/// The flying counter stays; the surveil is lent for the turn.
#[test]
fn farseeing_flockmate_lifts() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    enters(&mut g, 0, catalog::farseeing_flockmate());
    assert!(has(&g, bear, Keyword::Flying));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(has(&g, bear, Keyword::Flying));
}

#[test]
fn battle_myrsphere_finds_a_battle() {
    let mut g = pod(2);
    let siege = library(&mut g, 0, catalog::invasion_of_zendikar());
    enters(&mut g, 0, catalog::battle_myrsphere());
    assert!(on_board(&g, siege));
}

#[test]
fn phyrexian_esthetician_oils() {
    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::phyrexian_esthetician());
    let hound = ready(&mut g, 0, catalog::hound_of_urabrask());
    assert!(activate(&mut g, dead, 0, &[perm(hound)]) && exiled(&g, dead));
    assert_eq!((pt(&g, hound), has(&g, hound, Keyword::DoubleStrike)), ((7, 7), true));
}

/// Oildying: back once with oil, and with oil it stays dead.
#[test]
fn hound_of_urabrask_is_oildying() {
    let mut g = pod(2);
    let hound = ready(&mut g, 0, catalog::hound_of_urabrask());
    destroy(&mut g, hound);
    assert!(on_board(&g, hound) && pt(&g, hound) == (4, 4));
    destroy(&mut g, hound);
    assert!(in_graveyard(&g, 0, hound));
}

#[test]
fn leech_medic_prescribes_leeches() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::leech_medic());
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Leeches"));
}

#[test]
fn bram_swings_bread() {
    let mut g = pod(2);
    let bram = enters(&mut g, 0, catalog::bram_baguette_brawler());
    let food = find(&g, "Food");
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: food, target: bram }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bram), (3, 3));
}

/// Black, a land still, menacing, and a counter richer.
#[test]
fn the_swamp_kitten_wakes_a_swamp() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_swamp_kitten());
    let swamp = ready(&mut g, 0, catalog::swamp());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(is(&g, swamp, CardType::Land) && has(&g, swamp, Keyword::Menace));
    assert_eq!(pt(&g, swamp), (2, 2), "a +1/+1 counter and the Kitten");
}

#[test]
fn chic_likes_long_names() {
    let mut g = pod(2);
    let plain = ready(&mut g, 0, catalog::grizzly_bears());
    let chic = ready(&mut g, 0, catalog::the_knight_of_weeks());
    for (id, card) in [(plain, 0), (chic, 1)] {
        let before = cards(&g, 0);
        cast(&mut g, catalog::chic_ago(), &[perm(id)]);
        assert!(has(&g, id, Keyword::Hexproof) && cards(&g, 0) == before + card);
    }
}

#[test]
fn fear_and_loathing() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::fear_loathing(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Fear) && cards(&g, 0) == 1);
}

#[test]
fn investi_gate_copies_two_gates() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(3)]);
    cast(&mut g, catalog::investi_gate(), &[]);
    let gates = g
        .battlefield
        .iter()
        .filter(|c| c.definition.subtypes.land_types.contains(&LandType::Gate))
        .count();
    assert_eq!((gates, named(&g, "Clue")), (2, 1));
}

/// Two mana now; an upkeep later, the bill or the game.
#[test]
fn guild_pact_comes_due() {
    let mut g = pod(2);
    let pact = hand(&mut g, 0, catalog::guild_pact());
    g.perform_action(GameAction::CastSpell { card_id: pact, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 2);
    until(&mut g, 1, TurnStep::Upkeep);
    for _ in 0..200 {
        if g.is_game_over() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.is_game_over(), "nothing to pay with");
}

#[test]
fn brutal_command_is_brutal() {
    let mut g = pod(2);
    cast_modes(&mut g, catalog::brutal_command(), &[0, 1]);
    assert_eq!((named(&g, "Gingerbrute"), named(&g, "Brute Suit")), (1, 1));
}

#[test]
fn drive_to_work_comes_home() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::drive_to_work(), &[perm(bear)]);
    assert!(!on_board(&g, bear) && life(&g, 0) == 23);
    end_step(&mut g, 0);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// A million, and no shield stops it.
#[test]
fn a_dry_heat_cant_be_prevented() {
    let mut g = pod(2);
    let wall = ready(&mut g, 1, catalog::cho_manno_revolutionary());
    cast(&mut g, catalog::at_least_its_a_dry_heat(), &[perm(wall)]);
    assert!(in_graveyard(&g, 1, wall));
}

/// Only with a creature of your own; the other player's Arrest goes on it.
#[test]
fn would_you_have_done_the_same() {
    let mut g = pod(2);
    let victim = ready(&mut g, 1, catalog::craw_wurm());
    assert!(!legal(&g, catalog::would_you_have_done_the_same(), &[perm(victim)]));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::would_you_have_done_the_same(), &[perm(victim)]);
    assert!(in_graveyard(&g, 1, victim));
    let arrest = g.battlefield_find(find(&g, "Arrest")).unwrap();
    assert_eq!((arrest.controller, arrest.attached_to), (1, Some(bear)));
}

#[test]
fn call_up_emrakul() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::call_up_emrakul_to_help(), &[perm(bear)]);
    assert!(exiled(&g, bear) && tokens(&g, 0).len() == 1 && named(&g, "Emrakul, the Promised End") == 0);
}

/// Ten Insects, then seventeen counters; each spell of yours takes one off.
#[test]
fn seventeen_years_go_faster_with_spells() {
    let mut g = pod(2);
    let brood = cast(&mut g, catalog::seventeen_year_cicadas(), &[]);
    assert_eq!(named(&g, "Insect"), 10);
    let left = |g: &GameState| g.exile.iter().find(|c| c.id == brood).unwrap().counter_count(CounterType::Time);
    assert_eq!(left(&g), 17);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(left(&g), 16);
}

/// Four nights, each once; the last ends it.
#[test]
fn a_night_out_in_vegas() {
    let mut g = pod(2);
    let night = ready(&mut g, 0, catalog::night_out_in_vegas());
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Mode(0), DecisionAnswer::Mode(1)]);
    upkeep(&mut g, 0);
    upkeep(&mut g, 0);
    assert_eq!((foods(&g, 0), named(&g, "Performer")), (3, 2));
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), on_board(&g, night)), (5, false));

    let mut g = pod(2);
    let night = ready(&mut g, 0, catalog::another_night_in_vegas());
    script(&mut g, [DecisionAnswer::Mode(1), DecisionAnswer::Mode(1)]);
    upkeep(&mut g, 0);
    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(life(&g, 0), 22, "the life of the party");
    upkeep(&mut g, 0);
    assert_eq!((foods(&g, 0), on_board(&g, night)), (2, false));
}

/// Reload before damage: everyone untaps and there is another combat.
#[test]
fn save_point_reloads() {
    let mut g = pod(2);
    let save = ready(&mut g, 0, catalog::save_point());
    assert!(!activate(&mut g, save, 0, &[]), "not before combat");
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    attack(&mut g, bear, 1);
    assert!(activate(&mut g, save, 0, &[]));
    assert!(!tapped(&g, bear) && g.attacking.is_empty());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 1));
}

/// Only a Town of the exiled creature's owner sends it home.
#[test]
fn out_of_town_until_they_have_one() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let away = enters(&mut g, 0, catalog::out_of_town());
    assert!(exiled(&g, bear));
    enters(&mut g, 0, catalog::value_town());
    assert!(on_board(&g, away));
    enters(&mut g, 1, catalog::value_town());
    assert!(!on_board(&g, away) && on_board(&g, bear));
}

/// 21 is a Fibonacci number, 22 the lazy caterer's, 16 a square and one more of the caterer's.
#[test]
fn zimones_homework_is_graded() {
    for (total, food, fractals, grown) in [(20, 0, 0, 0), (21, 0, 1, 0), (22, 1, 0, 0), (16, 1, 0, 3), (25, 0, 0, 3)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::zimones_homework());
        let square = ready(&mut g, 0, catalog::grizzly_bears());
        let odd = ready(&mut g, 0, catalog::craw_wurm());
        g.players[0].life = total;
        end_step(&mut g, 0);
        assert_eq!(
            (foods(&g, 0), named(&g, "Fractal"), count(&g, square, CounterType::PlusOnePlusOne)),
            (food, fractals, grown),
            "{total}"
        );
        assert_eq!(count(&g, odd, CounterType::PlusOnePlusOne), 0);
    }
}

#[test]
fn unknown_event_snacks() {
    let mut g = pod(2);
    let peach = ready(&mut g, 0, catalog::joraga_peach());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..2 {
        enters(&mut g, 0, catalog::forest());
    }
    assert!(activate(&mut g, peach, 0, &[perm(bear)]));
    assert_eq!((life(&g, 0), pt(&g, bear)), (22, (4, 4)));

    let mut g = pod(2);
    let elixir = ready(&mut g, 0, catalog::moth_herb_elixir());
    put(&mut g, elixir, CounterType::AcquiredTaste, 5);
    assert!(activate(&mut g, elixir, 1, &[]));
    assert_eq!((life(&g, 0), cards(&g, 0)), (21, 2));

    let mut g = pod(2);
    let bag = enters(&mut g, 0, catalog::bag_of_stroopwafels());
    assert!(activate(&mut g, bag, 0, &[]));
    assert_eq!((count(&g, bag, CounterType::Stroopwafel), life(&g, 0), cards(&g, 0)), (7, 23, 1));

    let mut g = pod(2);
    let crate_ = ready(&mut g, 0, catalog::item_crate());
    assert!(activate(&mut g, crate_, 0, &[]));
    let item = tokens(&g, 0);
    assert!(item.len() == 1 && tapped(&g, item[0]));
}

#[test]
fn unknown_event_vehicles() {
    let mut g = pod(2);
    let car = ready(&mut g, 0, catalog::aetherflux_car());
    cast(&mut g, catalog::craw_wurm(), &[]);
    assert_eq!(count(&g, car, CounterType::Charge), 24);
    assert!(!activate(&mut g, car, 0, &[]));

    let mut g = pod(2);
    enters(&mut g, 0, catalog::davvols_birthdaymobile());
    let party = g.battlefield_find(find(&g, "Carnival of Souls")).unwrap();
    assert_eq!(party.controller, 1);

    let mut g = pod(2);
    let island = enters(&mut g, 0, catalog::the_belligerent_and_useless_island());
    assert!(tapped(&g, island) && is(&g, island, CardType::Land));
}

#[test]
fn famous_museum_collects() {
    let mut g = pod(2);
    let museum = ready(&mut g, 0, catalog::famous_museum());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    g.players[0].mana_pool = Default::default();
    g.perform_action(GameAction::ActivateAbility {
        card_id: museum,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 2);
}

/// Two, a card, then their hand in damage and yours in life.
#[test]
fn a_sword_of_everything() {
    let mut g = pod(2);
    let sword = ready(&mut g, 0, catalog::sword_of_fire_and_ice_and_war_and_peace());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(bear);
    assert!(pt(&g, bear) == (6, 6) && has(&g, bear, Keyword::Protection(Color::Red)));
    for _ in 0..3 {
        hand(&mut g, 1, catalog::island());
    }
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    hit(&mut g, bear);
    assert_eq!((life(&g, 1), life(&g, 0)), (20 - 6 - 2 - 3, 21));
}

#[test]
fn jitte_and_divining_top_spins() {
    let mut g = pod(2);
    let top = ready(&mut g, 0, catalog::jitte_and_divining_top());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(top).unwrap().attached_to = Some(bear);
    hit(&mut g, bear);
    assert_eq!(count(&g, top, CounterType::Charge), 2);
    assert!(activate_x(&mut g, top, 0, &[], None, Some(0)) && life(&g, 0) == 22);
    assert!(activate_x(&mut g, top, 0, &[], None, Some(2)));
    assert!(!on_board(&g, top) && g.players[0].library.first().is_some_and(|c| c.id == top));
}

#[test]
fn luxior_and_shadowspear_pierces() {
    let mut g = pod(2);
    let spear = ready(&mut g, 0, catalog::luxior_and_shadowspear());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, bear, CounterType::PlusOnePlusOne, 2);
    g.battlefield_find_mut(spear).unwrap().attached_to = Some(bear);
    assert!(pt(&g, bear) == (6, 6) && has(&g, bear, Keyword::Trample));
    let titan = ready(&mut g, 1, catalog::darksteel_colossus());
    assert!(activate(&mut g, spear, 0, &[]) && !has(&g, titan, Keyword::Indestructible));
}

#[test]
fn mindslaver_toolkit_changes_hands() {
    let mut g = pod(2);
    let kit = ready(&mut g, 0, catalog::mindslaver_toolkit());
    assert!(activate(&mut g, kit, 0, &[Target::Player(1)]));
    assert_eq!(g.battlefield_find(kit).unwrap().controller, 1);
}

#[test]
fn command_mine_wants_its_set() {
    for (tower, plant, mana) in [(true, false, 1), (true, true, 2)] {
        let mut g = pod(2);
        commander(&mut g, catalog::the_scholar_of_seas());
        let mine = ready(&mut g, 0, catalog::command_mine());
        if tower {
            ready(&mut g, 0, catalog::command_tower());
        }
        if plant {
            ready(&mut g, 0, catalog::command_power_plant());
        }
        g.perform_action(GameAction::ActivateAbility {
            card_id: mine,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        assert_eq!(g.players[0].mana_pool.total(), mana);
    }
}

/// Bolas or Ugin; defeated, Fate Reforged.
#[test]
fn the_dragon_brothers_fight() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(0)]);
    let war = enters(&mut g, 0, catalog::the_battle_of_dragon_brothers());
    assert!(!on_board(&g, bear) && count(&g, war, CounterType::Defense) == 6);
    let mut g = pod(2);
    let mut saga = *catalog::the_battle_of_dragon_brothers().back_face.unwrap();
    saga.no_mana_cost = false;
    let held = hand(&mut g, 1, catalog::craw_wurm());
    enters(&mut g, 0, saga);
    assert!(in_graveyard(&g, 1, held) && cards(&g, 0) == 7, "chapter I, Bolas");
}

/// The King's hit costs an attacker for a Grixis spell out of the hand.
#[test]
fn the_king_of_grixis_takes_tribute() {
    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::the_king_of_grixis());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    attack(&mut g, bear, 1);
    assert!(has(&g, bear, Keyword::Deathtouch));
    combat(&mut g);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, bear) && on_board(&g, king));
}

/// Free copies cast on a trigger: the mechs, the Prince and the Confluence.
#[test]
fn unknown_event_free_copies_resolve() {
    for def in [catalog::winters_demonmech(), catalog::chandras_dragonmech()] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::craw_wurm());
        let mech = ready(&mut g, 0, def);
        hit(&mut g, mech);
        assert_eq!(life(&g, 1).min(16), life(&g, 1));
        assert!(g.stack.is_empty());
    }
    let mut g = pod(2);
    enters(&mut g, 0, catalog::really_charming_prince());
    cast(&mut g, catalog::mysterious_confluence(), &[]);
    assert!(g.stack.is_empty());
}

#[test]
fn thats_no_moonmist_turns_things() {
    let mut g = pod(2);
    let wolf = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::thats_no_moonmist(), &[]);
    hit(&mut g, wolf);
    assert_eq!(life(&g, 1), 20, "only Phyrexians hurt anyone");
}

/// Commander spells have demonstrate; the legend rule leaves the copies be.
#[test]
fn try_my_deck_shares_the_commander() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::try_my_deck_elemental());
    let boss = hand(&mut g, 0, catalog::the_scholar_of_seas());
    g.players[0].commanders.push(boss);
    script(&mut g, [yes()]);
    assert!(cast_x(&mut g, boss, &[], None, None));
    assert!(on_board(&g, boss));
}

#[test]
fn unknown_event_deck_rules() {
    let shores = catalog::artifact_unknown_shores();
    assert!(shores.is_land() && shores.is_artifact());
    let flint = catalog::auntie_flint();
    assert!(flint.keywords.contains(&Keyword::Partner) && flint.statics_in_command_zone);
}

// ── unknown_event_d ─────────────────────────────────────────────────────────

/// Birds are Cowards: they don't attack, and don't block yours.
#[test]
fn crow_scarer_scares() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::crow_scarer());
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (2, 2));
    let (mine, theirs) = (tokens(&g, 0)[0], tokens(&g, 1)[0]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.clear_sickness(mine);
    assert!(!attack(&mut g, mine, 1) && attack(&mut g, bear, 1));
    assert!(!block(&mut g, &[(theirs, bear)]));
}

/// The first upkeep, from the command zone, mono-green: a tapped Forest.
#[test]
fn mr_wiggles_helps_once() {
    let mut g = pod(2);
    commander(&mut g, catalog::mr_wiggles_helpful_butterfly());
    let forest = library(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(forest))]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, forest) && tapped(&g, forest));
    let lands = g.battlefield.len();
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield.len(), lands, "only the first");
}

#[test]
fn the_goblin_mastermind_recruits_everything() {
    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::the_goblin_mastermind());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let types = |g: &GameState, id| g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&CreatureType::Goblin);
    assert!(types(&g, bear));
    hit(&mut g, boss);
    assert_eq!(tokens(&g, 0).len(), 1);
    // CR 113.6b — and from the command zone, a cleanup later too.
    let mut g = pod(2);
    commander(&mut g, catalog::the_goblin_mastermind());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let card = hand(&mut g, 0, catalog::savannah_lions());
    let goblin = R::HasCreatureType(CreatureType::Goblin);
    for _ in 0..2 {
        assert!(types(&g, bear));
        let held = g.players[0].hand.iter().find(|c| c.id == card).unwrap();
        assert!(g.evaluate_requirement_on_card(&goblin, held, 0));
        g.do_cleanup(&mut Vec::new());
    }
}

/// Mana of its own on a Goblin is experience; on anything else it is mana.
#[test]
fn the_goblin_sparring_grounds_trains() {
    let mut g = pod(2);
    let ring = enters(&mut g, 0, catalog::the_goblin_sparring_grounds());
    assert!(tapped(&g, ring));
    for (def, experience) in [(catalog::goblin_guide(), 1), (catalog::savannah_lions(), 1)] {
        g.battlefield_find_mut(ring).unwrap().tapped = false;
        g.players[0].mana_pool = Default::default();
        g.players[0].mana_pool.add(Color::White, 1);
        let spell = hand(&mut g, 0, def);
        g.perform_action(GameAction::ActivateAbility {
            card_id: ring,
            ability_index: 1,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        let _ = g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        drain_stack(&mut g);
        assert_eq!(g.players[0].experience, experience);
    }
    assert!(activate(&mut g, ring, 2, &[]));
    assert!(is(&g, ring, CardType::Creature) && is(&g, ring, CardType::Land) && pt(&g, ring) == (1, 1));
}

#[test]
fn the_magical_city_new_wakes() {
    let mut g = pod(2);
    let city = ready(&mut g, 0, catalog::the_magical_city_new());
    put(&mut g, city, CounterType::PlusOnePlusOne, 2);
    assert!(activate(&mut g, city, 3, &[]));
    assert!(pt(&g, city) == (3, 3) && is(&g, city, CardType::Creature) && !is(&g, city, CardType::Land));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(is(&g, city, CardType::Land) && !is(&g, city, CardType::Creature));
}

/// Hybrid pips, and the longest run of mana values.
#[test]
fn hybrids_and_curves_count() {
    let mut g = pod(2);
    let twist = ready(&mut g, 0, catalog::blended_twistling());
    assert_eq!(pt(&g, twist), (3, 3), "its own pip");
    ready(&mut g, 0, catalog::red_and_black_legac());
    assert_eq!(pt(&g, twist), (4, 4));

    let mut g = pod(2);
    let keeper = ready(&mut g, 0, catalog::the_curve_keeper());
    assert_eq!(pt(&g, keeper), (4, 3));
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::demon_detective());
    assert_eq!(pt(&g, keeper), (4, 3), "2 and 6");
    ready(&mut g, 0, catalog::growing_detective());
    assert_eq!(pt(&g, keeper), (5, 3), "2 and 3");
}

/// 3 and 4 make 5.
#[test]
fn xerex_squire_knows_pythagoras() {
    let mut g = pod(2);
    let squire = ready(&mut g, 0, catalog::xerex_squire());
    ready(&mut g, 0, catalog::gerrard_and_hanna());
    attack(&mut g, squire, 1);
    assert_eq!(pt(&g, squire), (5, 5));
}

#[test]
fn autumn_willow_and_baron_sengir_feed() {
    let mut g = pod(2);
    let baron = ready(&mut g, 0, catalog::autumn_willow_and_baron_sengir());
    let prey = ready(&mut g, 1, catalog::birds_of_paradise());
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, baron, 1) && block(&mut g, &[(prey, baron)]));
    combat(&mut g);
    assert_eq!(count(&g, baron, CounterType::PlusTwoPlusTwo), 1);
}

/// Its counters follow the target: poison on a player.
#[test]
fn arcbound_mamba_bites() {
    let mut g = pod(2);
    let mamba = enters(&mut g, 0, catalog::arcbound_mamba());
    assert_eq!(pt(&g, mamba), (2, 2));
    script(&mut g, [yes()]);
    destroy(&mut g, mamba);
    assert_eq!(g.players[1].poison_counters, 2);
}

#[test]
fn the_weekly_princess_brings_the_day() {
    use crabomination::game::types::DayNight;
    let mut g = pod(2);
    let princess = enters(&mut g, 0, catalog::the_weekly_princess());
    assert_eq!(g.day_night, Some(DayNight::Day));
    for dn in [DayNight::Night, DayNight::Day] {
        let mut ev = vec![];
        g.set_day_night(dn, &mut ev);
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
    }
    assert_eq!(count(&g, princess, CounterType::PlusOnePlusOne), 1);
    destroy(&mut g, princess);
    assert_eq!(g.day_night, None, "it stops being day or night");
}

/// Two hired Kinnans live side by side, and both dig.
#[test]
fn the_kinnan_hirer_hires() {
    let mut g = pod(2);
    let hirer = enters(&mut g, 0, catalog::the_kinnan_hirer());
    enters(&mut g, 0, catalog::the_kinnan_hirer());
    assert_eq!(named(&g, "Kinnan, Bonder Prodigy"), 2);
    let _ = hirer;
}

/// One "The" on the board; one in the graveyard comes back to hand, or a Treasure.
#[test]
fn the_sabertooth_wizard_joins_the_club() {
    let mut g = pod(2);
    let wizard = ready(&mut g, 0, catalog::the_sabertooth_wizard());
    assert_eq!(pt(&g, wizard), (4, 3));
    attack(&mut g, wizard, 1);
    assert_eq!((g.players[0].graveyard.len(), named(&g, "Treasure")), (4, 1));

    let mut g = pod(2);
    let wizard = ready(&mut g, 0, catalog::the_sabertooth_wizard());
    let dead = bury(&mut g, 0, catalog::the_knight_of_weeks());
    attack(&mut g, wizard, 1);
    assert!(in_hand(&g, 0, dead));
}

#[test]
fn urzas_hot_dog_stand_is_crewed_by_lunch() {
    let mut g = pod(2);
    let stand = ready(&mut g, 0, catalog::urzas_hot_dog_stand());
    assert!(activate(&mut g, stand, 1, &[]) && named(&g, "Hot Dog") == 2);
    g.battlefield_find_mut(stand).unwrap().tapped = false;
    assert!(activate(&mut g, stand, 2, &[]));
    assert!(pt(&g, stand) == (3, 3) && is(&g, stand, CardType::Creature));
    let dog = find(&g, "Hot Dog");
    g.battlefield_find_mut(dog).unwrap().tapped = false;
    assert!(activate(&mut g, dog, 0, &[]) && named(&g, "Treasure") == 1);
}

#[test]
fn heros_uncle_knows_a_duo() {
    let mut g = pod(2);
    let uncle = ready(&mut g, 0, catalog::heros_uncle());
    let duo = library(&mut g, 0, catalog::gerrard_and_hanna());
    script(&mut g, [DecisionAnswer::Search(Some(duo))]);
    destroy(&mut g, uncle);
    assert!(in_hand(&g, 0, duo));
}

/// Devotion to a wedge bounds the target.
#[test]
fn the_devoted_read_their_wedge() {
    let mut g = pod(2);
    let small = bury(&mut g, 0, catalog::sol_ring());
    let big = bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::devoted_sultai());
    assert!(in_hand(&g, 0, small) && in_graveyard(&g, 0, big), "devotion of one");

    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::devoted_jeskai());
    assert!(in_hand(&g, 1, elf) && on_board(&g, wurm));
}

#[test]
fn hidetsugus_poison_rite_counts_to_seven() {
    let mut g = pod(3);
    g.players[1].poison_counters = 6;
    assert!(!legal(&g, catalog::hidetsugus_poison_rite(), &[Target::Player(1)]));
    g.players[1].poison_counters = 7;
    cast(&mut g, catalog::hidetsugus_poison_rite(), &[Target::Player(1)]);
    assert!(g.players[1].eliminated);
}

/// The last nine, each doing its own thing once.
#[test]
fn unknown_event_e_does_what_it_says() {
    let mut g = pod(2);
    let barge = ready(&mut g, 0, catalog::the_wizardly_barge());
    let pilot = ready(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::Crew { vehicle: barge, crew_creatures: vec![pilot] }).unwrap();
    drain_stack(&mut g);
    attack(&mut g, barge, 1);
    drain_stack(&mut g);
    let mage = tokens(&g, 0)[0];
    assert!(g.computed_permanent(mage).unwrap().subtypes().creature_types.contains(&CreatureType::Wizard));

    // CR 113.6b — a conspiracy's static from the command zone.
    let mut g = pod(2);
    commander(&mut g, catalog::everyones_an_impostor());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(has(&g, bear, Keyword::Changeling));

    // CR 104.3 — nobody loses at 0 life; an empty table of libraries wins.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::platinum_persecutor());
    for p in &mut g.players {
        p.life = 0;
        p.library.clear();
    }
    g.check_state_based_actions();
    assert!(!g.is_game_over());
    upkeep(&mut g, 0);
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn invasion_specialist_and_the_ooze_army() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::invasion_specialist());
    let battle = ready(&mut g, 0, catalog::invasion_of_zendikar());
    let before = cards(&g, 0);
    put(&mut g, battle, CounterType::Defense, 3);
    let defense = count(&g, battle, CounterType::Defense);
    assert!(activate(&mut g, battle, 0, &[]));
    assert_eq!((cards(&g, 0) - before, life(&g, 0), defense - count(&g, battle, CounterType::Defense)), (1, 19, 3));

    // Phyrexian, Cleric, Bear, Shapeshifter's own changeling aside.
    ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::changeling_outcast());
    cast(&mut g, catalog::you_and_ooze_army(), &[]);
    let army = tokens(&g, 0)[0];
    assert_eq!(count(&g, army, CounterType::PlusOnePlusOne), 3);
}

/// CR 903.8 / 903.10a — the tax and the damage are forgotten.
#[test]
fn shedding_snake_and_soul_drainer_forget() {
    let mut g = pod(2);
    commander(&mut g, catalog::isamaru_hound_of_konda());
    let mine = g.players[0].commanders[0];
    g.commander_cast_count.insert(mine, 3);
    script(&mut g, [yes()]);
    // Cast: in a Commander game an arrival's trigger waits for the sweep after a resolution.
    cast(&mut g, catalog::shedding_snake(), &[]);
    assert_eq!((g.commander_cast_count.get(&mine).copied().unwrap_or(0), life(&g, 0)), (0, 18));

    let foe = ready(&mut g, 1, catalog::isamaru_hound_of_konda());
    g.players[1].commanders.push(foe);
    g.record_commander_damage(0, foe, 9);
    cast(&mut g, catalog::soul_drainer(), &[]);
    assert!(!on_board(&g, foe));
    assert_eq!(g.commander_damage.get(&(0, foe)), None);
}

#[test]
fn gingerbehemoth_and_karlovs_crossbow() {
    let mut g = pod(2);
    for _ in 0..2 {
        let food = ready(&mut g, 0, catalog::gingerbrute());
        let eaten = Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Artifact };
        resolve(&mut g, &eaten, food, 0);
    }
    let golem = hand(&mut g, 0, catalog::gingerbehemoth());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: golem, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();

    let mut g = pod(2);
    let bow = ready(&mut g, 0, catalog::karlovs_crossbow());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(bow).unwrap().attached_to = Some(bear);
    attack(&mut g, bear, 1);
    drain_stack(&mut g);
    assert!(!on_board(&g, foe) && !on_board(&g, bow));
}
