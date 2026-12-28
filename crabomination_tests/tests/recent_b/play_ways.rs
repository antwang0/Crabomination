//! What a person can do from the client (`ClientView::play_ways`, `game/play_ways.rs`): every action the client
//! sends is one the server listed, and the cards that pay for it are theirs to name.

use crabomination::card::{CardDefinition, CardId, Keyword};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::net::{PlayWay, WayZone};

use super::cmdr_kit::on_top;
use super::judge_kit::*;

/// Seat 0 is a person, with mana for anything: every choice made on the way is put to it.
fn person(n: usize) -> GameState {
    let mut g = pod(n);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    flood(&mut g, 0);
    g
}

fn ways(g: &GameState, id: CardId) -> Vec<PlayWay> {
    g.compute_hand_affordances(0).play_ways.into_iter().filter(|w| w.card == id).collect()
}

/// Takes the one way to play `id` whose label holds `says`.
#[track_caller]
fn take(g: &mut GameState, id: CardId, says: &str, at: Option<Target>) {
    let found = ways(g, id);
    let way = found.iter().find(|w| w.label.contains(says)).unwrap_or_else(|| panic!("no {says:?} in {found:?}"));
    assert_eq!(way.needs_target, at.is_some(), "{way:?}");
    g.perform_action(way.aimed(at)).expect("offered, so taken");
}

#[track_caller]
fn pick(g: &mut GameState, ids: &[CardId]) {
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(ids.to_vec()))).expect("answered");
}

/// The candidates of the cards question now open, and how many it wants.
fn asked(g: &GameState) -> (Vec<CardId>, u32, u32) {
    match &g.pending_decision.as_ref().expect("a question").decision {
        Decision::ChooseCards { candidates, min, max, .. } => (candidates.iter().map(|(id, _)| *id).collect(), *min, *max),
        d => panic!("{d:?}"),
    }
}

/// CR 702.66 — delve exiles the cards the caster names.
#[test]
fn a_person_delves_with_the_cards_they_name() {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let cut = hand(&mut g, 0, catalog::murderous_cut());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let buried: Vec<CardId> = (0..4).map(|_| bury(&mut g, 0, catalog::forest())).collect();
    for _ in 0..2 {
        ready(&mut g, 0, catalog::swamp());
    }
    take(&mut g, cut, "delve", Some(perm(bear)));
    let (from, min, max) = asked(&g);
    assert_eq!((from.len(), min, max), (4, 3, 4), "two Swamps leave three of the five");
    pick(&mut g, &buried[1..]);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear));
    assert!(in_graveyard(&g, 0, buried[0]) && exiled(&g, buried[3]));
}

/// CR 702.143c — a foretold card is cast from exile, on a later turn.
#[test]
fn a_person_casts_what_they_foretold() {
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::behold_the_multiverse());
    g.perform_action(GameAction::Foretell { card_id: id }).expect("foretold");
    assert!(ways(&g, id).is_empty(), "not this turn");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    flood(&mut g, 0);
    let way = &ways(&g, id)[0];
    assert_eq!(way.zone, WayZone::Exile);
    take(&mut g, id, "foretold", None);
    assert!(g.stack.iter().any(|s| matches!(s, crabomination::game::types::StackItem::Spell { card, .. } if card.id == id)));
}

/// CR 702.170d, 716.3d — a plotted card, and a creature whose adventure is over.
#[test]
fn a_person_casts_from_exile_what_waits_there() {
    let mut g = person(2);
    let plotted = hand(&mut g, 0, catalog::railway_brawler());
    g.perform_action(GameAction::Plot { card_id: plotted }).expect("plotted");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    flood(&mut g, 0);
    take(&mut g, plotted, "plotted", None);
    drain_stack(&mut g);
    assert!(on_board(&g, plotted));

    let mut g = person(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    let stomp = GameAction::CastAdventure {
        card_id: giant,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(stomp).expect("Stomp");
    drain_stack(&mut g);
    assert!(exiled(&g, giant));
    flood(&mut g, 0);
    take(&mut g, giant, "Cast it", None);
    drain_stack(&mut g);
    assert!(on_board(&g, giant));
}

/// CR 702.127 — an aftermath half, from the graveyard.
#[test]
fn a_person_casts_an_aftermath_half() {
    let mut g = person(2);
    let id = bury(&mut g, 0, catalog::dusk_dawn());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(ways(&g, id)[0].zone, WayZone::Graveyard);
    take(&mut g, id, "Aftermath", None);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, bear) && exiled(&g, id));
}

/// CR 702.41 — entwine is offered beside the plain cast.
#[test]
fn a_person_entwines() {
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::tooth_and_nail());
    take(&mut g, id, "entwine", None);
    assert!(g.stack.iter().any(|s| matches!(s, crabomination::game::types::StackItem::Spell { card, .. } if card.id == id)));
}

/// CR 702.49 — ninjutsu, one way for each unblocked attacker.
#[test]
fn a_person_uses_ninjutsu() {
    let mut g = person(2);
    let ninja = hand(&mut g, 0, catalog::fallen_shinobi());
    let one = ready(&mut g, 0, catalog::ornithopter());
    let two = ready(&mut g, 0, catalog::grizzly_bears());
    let swing = [one, two].map(|attacker| Attack { attacker, target: AttackTarget::Player(1) });
    begin(&mut g, 0, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(swing.to_vec())).expect("attacks");
    drain_stack(&mut g);
    assert!(ways(&g, ninja).is_empty(), "nothing is unblocked yet");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    flood(&mut g, 0);
    assert_eq!(ways(&g, ninja).len(), 2);
    take(&mut g, ninja, "Ornithopter", None);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, one) && on_board(&g, ninja));
}

/// CR 702.140a — mutate, over or under each host.
#[test]
fn a_person_mutates() {
    let mut g = person(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::elite_vanguard());
    let id = hand(&mut g, 0, catalog::everquill_phoenix());
    let found = ways(&g, id);
    assert_eq!(found.len(), 2, "a Human is no host: {found:?}");
    take(&mut g, id, "under", None);
    drain_stack(&mut g);
    assert_eq!(name(&g, bear), "Grizzly Bears");
    assert!(has(&g, bear, Keyword::Flying));
}

/// CR 702.153 — casualty, one way for each creature worth telling apart.
#[test]
fn a_person_pays_casualty() {
    let mut g = person(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::ornithopter());
    let id = hand(&mut g, 0, catalog::a_little_chat());
    assert_eq!(ways(&g, id).len(), 1);
    take(&mut g, id, "Grizzly Bears", None);
    assert!(in_graveyard(&g, 0, bear));
}

/// CR 702.138 — an escape's cards are the caster's pick.
#[test]
fn a_person_names_what_escapes_exile() {
    let mut g = person(2);
    let id = bury(&mut g, 0, catalog::woe_strider());
    let buried: Vec<CardId> = (0..6).map(|_| bury(&mut g, 0, catalog::forest())).collect();
    let cast = GameAction::CastEscape {
        card_id: id,
        exile_cards: vec![],
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).expect("asks");
    let (from, min, max) = asked(&g);
    assert_eq!((from.len(), min, max), (6, 4, 4));
    pick(&mut g, &buried[2..]);
    assert!(in_graveyard(&g, 0, buried[0]) && in_graveyard(&g, 0, buried[1]));
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

/// Nethergoyf escapes on four card types, however many cards that takes.
#[test]
fn nethergoyf_escapes_on_card_types() {
    let mut g = person(2);
    let id = bury(&mut g, 0, catalog::nethergoyf());
    let lands: Vec<CardId> = (0..4).map(|_| bury(&mut g, 0, catalog::forest())).collect();
    let cast = |exile_cards: Vec<CardId>| GameAction::CastEscape {
        card_id: id,
        exile_cards,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(!g.would_accept(cast(lands.clone())), "four lands are one card type");
    let arbor = bury(&mut g, 0, catalog::ornithopter());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    assert!(g.would_accept(cast(vec![lands[0], arbor, bolt])), "land, artifact creature, instant");
    assert!(g.compute_hand_affordances(0).castable_graveyard.contains(&id));
}

/// CR 702.176 — "Cast with Bargain" asks what to sacrifice (it went out unbargained).
#[test]
fn a_person_names_the_bargain() {
    let mut g = person(2);
    let trinket = ready(&mut g, 0, catalog::ornithopter());
    ready(&mut g, 0, catalog::grizzly_bears());
    let id = hand(&mut g, 0, catalog::beseech_the_mirror());
    let cast = GameAction::CastSpellBargain {
        card_id: id,
        sacrifice: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).expect("asks");
    assert_eq!(asked(&g).0, vec![trinket]);
    pick(&mut g, &[trinket]);
    assert!(in_graveyard(&g, 0, trinket));
}

fn declare(g: &mut GameState, defs: Vec<CardDefinition>) -> Vec<CardId> {
    let ids: Vec<CardId> = defs.into_iter().map(|d| ready(g, 0, d)).collect();
    begin(g, 0, TurnStep::DeclareAttackers);
    let swing = ids.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect();
    g.perform_action(GameAction::DeclareAttackers(swing)).expect("attacks");
    ids
}

/// CR 508.1g — exerting is the attacking player's choice, attacker by attacker.
#[test]
fn a_person_says_who_exerts() {
    for exerting in [true, false] {
        let mut g = person(2);
        let ids = declare(&mut g, vec![catalog::glory_bound_initiate(), catalog::grizzly_bears()]);
        assert_eq!(asked(&g).0, vec![ids[0]]);
        pick(&mut g, if exerting { &ids[..1] } else { &[] });
        drain_stack(&mut g);
        assert_eq!(pt(&g, ids[0]).0 > 3, exerting);
    }
}

/// CR 702.22c — attackers band when the attacking player says so.
#[test]
fn a_person_forms_a_band() {
    let mut g = person(2);
    let ids = declare(&mut g, vec![catalog::benalish_hero(), catalog::grizzly_bears()]);
    pick(&mut g, &ids);
    assert!(g.pending_decision.is_none());
    assert_eq!(g.attack_bands_view().len(), 1);
}

/// CR 702.180 — harmonize may tap a creature, and it is the caster who says which.
#[test]
fn a_person_harmonizes_with_a_creature() {
    let mut g = person(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = bury(&mut g, 0, catalog::roamers_routine());
    let cast = GameAction::CastHarmonize {
        card_id: id,
        tap_creature: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    for tap in [true, false] {
        let mut g = g.clone();
        g.perform_action(cast.clone()).expect("asks");
        pick(&mut g, if tap { std::slice::from_ref(&bear) } else { &[] });
        assert!(g.pending_decision.is_none(), "asked once");
        assert_eq!(tapped(&g, bear), tap);
    }
}

/// CR 702.62a — suspend X: an X for each amount the mana reaches.
#[test]
fn a_person_suspends_for_x() {
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::aeon_chronicler());
    assert!(ways(&g, id).len() > 2);
    take(&mut g, id, "X = 2", None);
    assert!(exiled(&g, id));
}

/// CR 702.139a — a companion comes from outside the game for {3}.
#[test]
fn a_person_calls_their_companion() {
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::lurrus_of_the_dream_den());
    let at = g.players[0].hand.iter().position(|c| c.id == id).unwrap();
    let card = g.players[0].hand.remove(at);
    g.players[0].sideboard.push(card);
    take(&mut g, id, "Companion", None);
    assert!(in_hand(&g, 0, id));
}

fn say(g: &mut GameState, answer: DecisionAnswer) {
    g.perform_action(GameAction::SubmitDecision(answer)).expect("answered");
}

fn spell(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

/// CR 601.2b — "sacrifice a creature or pay {3}{B}" is the caster's choice while they can do both.
#[test]
fn a_person_may_pay_rather_than_sacrifice() {
    for pays in [true, false] {
        let mut g = person(2);
        let mine = ready(&mut g, 0, catalog::grizzly_bears());
        let theirs = ready(&mut g, 1, catalog::grizzly_bears());
        let id = hand(&mut g, 0, catalog::eaten_alive());
        let mana = g.players[0].mana_pool.total();
        g.perform_action(spell(id, Some(perm(theirs)))).expect("asks");
        say(&mut g, DecisionAnswer::Bool(pays));
        assert!(g.pending_decision.is_none(), "{:?}", g.pending_decision);
        assert_eq!(on_board(&g, mine), pays);
        assert_eq!(mana - g.players[0].mana_pool.total(), if pays { 5 } else { 1 });
    }
}

/// CR 601.2b — "sacrifice a creature or discard a card": either, whatever the engine would rather.
#[test]
fn a_person_says_which_of_two_costs() {
    for (i, discards) in [(0, false), (1, true)] {
        let mut g = person(2);
        let mine = ready(&mut g, 0, catalog::grizzly_bears());
        let theirs = ready(&mut g, 1, catalog::grizzly_bears());
        let spare = hand(&mut g, 0, catalog::forest());
        let id = hand(&mut g, 0, catalog::bone_shards());
        g.perform_action(spell(id, Some(perm(theirs)))).expect("asks");
        say(&mut g, DecisionAnswer::Amount(i));
        assert_eq!((in_graveyard(&g, 0, mine), in_graveyard(&g, 0, spare)), (!discards, discards));
    }
}

/// CR 701.59 — "you may collect evidence" can be declined.
#[test]
fn a_person_may_keep_their_evidence() {
    for declines in [true, false] {
        let mut g = person(2);
        let bodies: Vec<CardId> = (0..4).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
        let theirs = ready(&mut g, 1, catalog::grizzly_bears());
        ready(&mut g, 0, catalog::grizzly_bears());
        let id = hand(&mut g, 0, catalog::behind_the_mask());
        g.perform_action(spell(id, Some(perm(theirs)))).expect("asks");
        say(&mut g, DecisionAnswer::Bool(declines));
        if !declines {
            pick(&mut g, &bodies[..3]);
        }
        assert_eq!(exiled(&g, bodies[0]), !declines);
        assert!(!exiled(&g, bodies[3]));
    }
}

/// Corpse Lunge: the card it exiles, for its power, is the caster's.
#[test]
fn a_person_names_the_corpse() {
    let mut g = person(2);
    let small = bury(&mut g, 0, catalog::grizzly_bears());
    let big = bury(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let id = hand(&mut g, 0, catalog::corpse_lunge());
    g.perform_action(spell(id, Some(perm(theirs)))).expect("asks");
    pick(&mut g, &[small]);
    assert!(exiled(&g, small) && in_graveyard(&g, 0, big));
}

/// CR 702.139 — a companion is one only if the starting deck meets its condition, and a player has one.
#[test]
fn a_companion_needs_its_deck() {
    use crabomination::series::seat_sideboard;
    use std::sync::Arc;
    let side = [Arc::new(catalog::lurrus_of_the_dream_den()), Arc::new(catalog::jegantha_the_wellspring())];
    let called = |deck: CardDefinition| {
        let mut g = person(2);
        g.players[0].library.clear();
        for _ in 0..60 {
            g.add_card_to_library(0, deck.clone());
        }
        seat_sideboard(&mut g, 0, &side, true);
        g
    };
    let companions = |g: &GameState| g.compute_hand_affordances(0).play_ways.iter().filter(|w| w.zone == WayZone::Outside).count();
    let mut small = called(catalog::grizzly_bears());
    assert_eq!(companions(&small), 2);
    let lurrus = small.players[0].sideboard[0].id;
    take(&mut small, lurrus, "Companion", None);
    flood(&mut small, 0);
    assert_eq!(companions(&small), 0, "one companion a player");
    assert_eq!(companions(&called(catalog::craw_wurm())), 0, "six mana, two green: neither's deck");
}

/// CR 107.3a — X is announced however the spell is cast: foretold, aftermath, off the board for its cost.
#[test]
fn a_person_names_x_on_every_road() {
    let amount = |g: &GameState| match &g.pending_decision.as_ref().expect("a question").decision {
        Decision::ChooseAmount { max, .. } => *max,
        d => panic!("{d:?}"),
    };
    // Starnheim Unleashed, foretold for {X}{X}{W}: X Angels.
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::starnheim_unleashed());
    g.perform_action(GameAction::Foretell { card_id: id }).expect("foretold");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    flood(&mut g, 0);
    take(&mut g, id, "foretold", None);
    assert!(amount(&g) >= 2);
    say(&mut g, DecisionAnswer::Amount(2));
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2);
    // Ribbons, {X}{B}{B}: each opponent loses X life.
    let mut g = person(2);
    let id = bury(&mut g, 0, catalog::cut_ribbons());
    let before = life(&g, 1);
    take(&mut g, id, "Aftermath", None);
    say(&mut g, DecisionAnswer::Amount(3));
    drain_stack(&mut g);
    assert_eq!(before - life(&g, 1), 3);
    // Shark Typhoon, cycled for {X}{1}{U}: an X/X Shark.
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::shark_typhoon());
    g.perform_action(GameAction::Cycle { card_id: id, x_value: None }).expect("asks");
    say(&mut g, DecisionAnswer::Amount(4));
    drain_stack(&mut g);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (4, 4));
}

/// CR 903.8 — a commander's other face, adventure, kicker and morph are cast from the command zone too.
#[test]
fn a_person_casts_a_commander_every_way_it_goes() {
    let labels = |def: CardDefinition| {
        let mut g = person(2);
        ready(&mut g, 0, catalog::grizzly_bears());
        g.seat_commanders(0, vec![def]);
        flood(&mut g, 0);
        let out = g.compute_hand_affordances(0).play_ways;
        out.into_iter().filter(|w| w.zone == WayZone::Command).map(|w| w.label).collect::<Vec<_>>()
    };
    assert!(labels(catalog::esika_god_of_the_tree()).iter().any(|l| l.contains("The Prismatic Bridge")));
    assert!(labels(catalog::kellan_the_fae_blooded()).iter().any(|l| l.contains("Birthright Boon")));
    assert!(labels(catalog::josu_vess_lich_knight()).iter().any(|l| l.contains("kicked")));
}

/// An impulse-drawn spell that needs a target is aimed like any other (its tile cast it at nothing, and was refused).
#[test]
fn a_person_aims_what_they_may_play_from_exile() {
    let mut g = person(2);
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::reckless_impulse(), &[]);
    assert!(exiled(&g, bolt));
    flood(&mut g, 0);
    take(&mut g, bolt, "Cast it", Some(Target::Player(1)));
    let before = life(&g, 1);
    drain_stack(&mut g);
    assert_eq!(before - life(&g, 1), 3);
}

/// CR 601.2b — a modal flashback has a row for each of its modes.
#[test]
fn a_person_names_the_mode_of_a_graveyard_cast() {
    let mut g = person(2);
    let relic = ready(&mut g, 1, catalog::ornithopter());
    let id = bury(&mut g, 0, catalog::wreck_and_rebuild());
    let found = ways(&g, id);
    assert_eq!(found.len(), 2, "{found:?}");
    let wreck = found.iter().find(|w| w.needs_target).expect("destroy");
    g.perform_action(wreck.aimed(Some(perm(relic)))).expect("offered, so taken");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, relic) && exiled(&g, id));
}

/// The client passes priority where `has_a_play` is false: it must see an instant adventure, a pitch cost, a split
/// card's right half and a morph to turn up.
#[test]
fn the_view_knows_there_is_something_to_play() {
    let sees = |setup: &dyn Fn(&mut GameState)| {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        setup(&mut g);
        begin(&mut g, 1, TurnStep::End);
        g.priority.player_with_priority = 0;
        crabomination::server::view::project(&g, 0).has_a_play()
    };
    assert!(!sees(&|g| {
        hand(g, 0, catalog::grizzly_bears());
        flood(g, 0);
    }));
    assert!(sees(&|g| {
        ready(g, 1, catalog::grizzly_bears());
        hand(g, 0, catalog::bonecrusher_giant());
        flood(g, 0);
    }));
    assert!(sees(&|g| {
        ready(g, 1, catalog::ornithopter());
        hand(g, 0, catalog::force_of_vigor());
        hand(g, 0, catalog::craw_wurm());
    }));
}

/// Hogaak, which no mana can pay for, has a row that taps and exiles for it.
#[test]
fn a_person_casts_hogaak() {
    let mut g = person(2);
    let id = hand(&mut g, 0, catalog::hogaak_arisen_necropolis());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 0, catalog::gravecrawler());
    }
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    take(&mut g, id, "Cast it", None);
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

/// CR 107.4f — a person pays a Phyrexian symbol with life though the Island is untapped, or with the Island.
#[test]
fn cr_107_4f_a_person_picks_life_or_mana() {
    for (way, lost, tapped_island) in [(0, 2, false), (1, 0, true)] {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let island = ready(&mut g, 0, catalog::island());
        let probe = g.add_card_to_hand(0, catalog::gitaxian_probe());
        let before = life(&g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: probe,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        assert!(g.pending_decision.is_some(), "asked");
        g.submit_decision(DecisionAnswer::Amount(way)).unwrap();
        assert_eq!((before - life(&g, 0), tapped(&g, island)), (lost, tapped_island));
        assert_eq!(g.stack.len(), 1);
    }
}

/// CR 601.2b — a cost of several different sacrifices is paid with the ones a person names.
#[test]
fn a_person_names_each_sacrifice() {
    let mut g = person(2);
    let forge = ready(&mut g, 0, catalog::urborg_panther());
    let ids = [catalog::feral_shadow, catalog::feral_shadow, catalog::breathstealer].map(|d| ready(&mut g, 0, d()));
    assert!(activate_by(&mut g, 0, forge, 1, &[]));
    let (all, min, max) = asked(&g);
    assert_eq!((all.len(), min, max), (3, 2, 2));
    pick(&mut g, &[ids[1], ids[2]]);
    assert!(on_board(&g, ids[0]) && !on_board(&g, ids[1]) && !on_board(&g, ids[2]));
}

/// CR 702.158 — "you choose a sector": a person places each of their creatures.
#[test]
fn a_person_picks_a_sector() {
    let mut g = person(2);
    ready(&mut g, 0, catalog::space_beleren());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.submit_decision(DecisionAnswer::Amount(2)).unwrap();
    assert_eq!(g.battlefield_find(bear).unwrap().sector, Some(crabomination::card::Sector::ALL[2]));
}

/// CR 614.12a — a land that asks twice as it enters (a type, then 2 life or tapped) gets both answers.
#[test]
fn a_played_land_asks_both_its_questions() {
    for (way, lost) in [(0, 2), (1, 0)] {
        let mut g = person(2);
        let passage = g.add_card_to_hand(0, catalog::multiversal_passage());
        let before = life(&g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::PlayLand(passage)).unwrap();
        let first = match &g.pending_decision.as_ref().expect("the type").decision {
            Decision::ChooseOption { .. } => DecisionAnswer::Amount(0),
            Decision::ChooseColor { .. } => DecisionAnswer::Color(crabomination::mana::Color::Green),
            d => panic!("{d:?}"),
        };
        g.submit_decision(first).unwrap();
        let Decision::ChooseMode { mode_texts, .. } = &g.pending_decision.as_ref().unwrap().decision else { panic!() };
        assert!(mode_texts.len() == 2 && mode_texts.iter().all(|t| !t.is_empty() && !t.contains("target")), "{mode_texts:?}");
        g.submit_decision(DecisionAnswer::Mode(way)).expect("then the life");
        assert!(g.pending_decision.is_none());
        assert_eq!((before - life(&g, 0), tapped(&g, passage)), (lost, lost == 0));
    }
}

/// CR 701.28 — "as this transforms, attach it to a player" finishes at once, a person's too, on the stack or off it.
#[test]
fn a_curse_turned_off_the_stack_lands_on_someone() {
    use crabomination::game::types::DayNight;
    let mut g = pod(3);
    let curse = cast(&mut g, catalog::curse_of_leeches(), &[Target::Player(2)]);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    for (to, on_someone) in [(DayNight::Night, false), (DayNight::Day, true)] {
        g.set_day_night(to, &mut vec![]);
        g.check_state_based_actions();
        assert_eq!(g.battlefield_find(curse).unwrap().attached_to_player.is_some(), on_someone);
        assert!(g.pending_decision.is_none());
    }
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PassPriority).expect("nothing is left to ask");
    assert!(g.pending_decision.is_none());
}

/// CR 702.136a / 702.82a / 614.12 — riot, devour and the body a shapeshifter enters with are its controller's.
#[test]
fn a_person_says_how_it_enters() {
    let cast_now = |g: &mut GameState, def: CardDefinition| {
        let id = g.add_card_to_hand(0, def);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        id
    };
    for (way, counters) in [(0, 0), (1, 1)] {
        let mut g = person(2);
        let hound = cast_now(&mut g, catalog::zhur_taa_goblin());
        g.submit_decision(DecisionAnswer::Amount(way)).unwrap();
        assert_eq!(count(&g, hound, crabomination::card::CounterType::PlusOnePlusOne), counters);
        assert_eq!(has(&g, hound, Keyword::Haste), counters == 0);
    }
    let mut g = person(2);
    let clay = cast_now(&mut g, catalog::primal_clay());
    g.submit_decision(DecisionAnswer::Amount(2)).unwrap();
    assert_eq!(pt(&g, clay), (1, 6));
    let food = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    let dragon = cast_now(&mut g, catalog::thunder_thrash_elder());
    pick(&mut g, &food[..1]);
    assert!(!on_board(&g, food[0]) && on_board(&g, food[1]));
    assert_eq!(count(&g, dragon, crabomination::card::CounterType::PlusOnePlusOne), 3);
}

/// CR 400.11 — the card a wish brings in is the wisher's pick.
#[test]
fn a_person_wishes_for_the_card_they_name() {
    let mut g = person(2);
    let ids = [catalog::lava_spike(), catalog::duress()].map(|d| {
        let id = g.add_card_to_hand(0, d);
        let at = g.players[0].hand.iter().position(|c| c.id == id).unwrap();
        let card = g.players[0].hand.remove(at);
        g.players[0].sideboard.push(card);
        id
    });
    let wish = g.add_card_to_hand(0, catalog::burning_wish());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: wish, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    pick(&mut g, &ids[1..]);
    assert!(in_hand(&g, 0, ids[1]) && !in_hand(&g, 0, ids[0]));
}

/// CR 509.1b — the view says which blockers may take more than one attacker.
#[test]
fn a_blocker_of_several_says_so() {
    let mut g = pod(2);
    let (guard, bear) = (ready(&mut g, 1, catalog::palace_guard()), ready(&mut g, 1, catalog::grizzly_bears()));
    let foe = ready(&mut g, 0, catalog::hill_giant());
    assert!(attack(&mut g, foe, 1));
    g.step = TurnStep::DeclareBlockers;
    g.players[1].wants_ui = true;
    let cv = crabomination::server::view::project(&g, 1);
    assert!(cv.legal_blockers.contains(&bear) && cv.most_blocks(bear) == 1);
    assert!(cv.most_blocks(guard) > 1);
}

/// Three plays a sweep found nobody was offered: "X can't be 0", and helpers that also make the mana.
#[test]
fn plays_a_first_guess_refuses_are_offered() {
    let mut g = pod(2);
    let lair = ready(&mut g, 0, catalog::lair_of_the_hydra());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::forest());
    }
    g.priority.player_with_priority = 0;
    assert!(g.compute_hand_affordances(0).activatable_permanents.contains(&lair));

    let mut g = pod(2);
    let cannoneer = g.add_card_to_hand(0, catalog::kappa_cannoneer());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::ornithopter());
    }
    for d in [catalog::sol_ring(), catalog::mox_sapphire()] {
        ready(&mut g, 0, d);
    }
    g.priority.player_with_priority = 0;
    assert!(g.compute_hand_affordances(0).convokable.contains(&cannoneer));
}

/// CR 115.1, 702.6c — what the client rings while an ability or an Equipment is aimed is what the engine would take:
/// shroud, hexproof and "creature" included.
#[test]
fn every_aim_offered_is_taken_and_every_other_refused() {
    use crabomination::net::Aimed;
    let mut g = person(3);
    let ballista = g.add_card_to_battlefield(0, catalog::walking_ballista());
    g.battlefield_find_mut(ballista).unwrap().add_counters(crabomination::card::CounterType::PlusOnePlusOne, 3);
    let greaves = g.add_card_to_battlefield(0, catalog::lightning_greaves());
    let jace = g.add_card_to_battlefield(0, catalog::jace_the_mind_sculptor());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let shrouded = g.add_card_to_battlefield(0, CardDefinition { keywords: vec![Keyword::Shroud], ..catalog::grizzly_bears() });
    let theirs = g.add_card_to_battlefield(1, CardDefinition { keywords: vec![Keyword::Hexproof], ..catalog::grizzly_bears() });
    let open = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.add_card_to_battlefield(2, catalog::forest());
    for id in [ballista, bear, shrouded] {
        g.clear_sickness(id);
    }
    let aims = g.compute_hand_affordances(0).aims;
    let all: Vec<CardId> = g.battlefield.iter().map(|c| c.id).collect();
    for aim in &aims {
        let act = |t: Target| Some(match aim.of {
            Aimed::Ability { source, index, mode } => GameAction::ActivateAbility {
                card_id: source, ability_index: index, target: Some(t), additional_targets: vec![], x_value: None, mode,
            },
            Aimed::Loyalty { source, index } => {
                GameAction::ActivateLoyaltyAbility { card_id: source, ability_index: index, target: Some(t), x_value: None }
            }
            Aimed::Equip(equipment) => match t {
                Target::Permanent(target) => GameAction::Equip { equipment, target },
                Target::Player(_) => return None,
            },
        });
        for &id in &all {
            let takes = act(Target::Permanent(id)).is_some_and(|a| g.would_accept(a));
            assert_eq!(takes, aim.permanents.contains(&id), "{aim:?} at {id:?}");
        }
        for p in 0..3 {
            let takes = act(Target::Player(p)).is_some_and(|a| g.would_accept(a));
            assert_eq!(takes, aim.players.contains(&p), "{aim:?} at player {p}");
        }
    }
    let of = |of| aims.iter().find(|a| a.of == of).unwrap_or_else(|| panic!("{of:?} in {aims:?}"));
    assert_eq!(of(Aimed::Equip(greaves)).permanents, [ballista, bear]);
    let ping = of(Aimed::Ability { source: ballista, index: 0, mode: None });
    assert_eq!((ping.players.len(), ping.permanents.contains(&jace), ping.permanents.contains(&theirs)), (3, true, false));
    let bounce = of(Aimed::Loyalty { source: jace, index: 2 });
    assert_eq!(bounce.permanents, [ballista, bear, open]);
}
/// A row of the ability menu says what the ability does and to what.
#[test]
fn a_menu_row_says_what_the_ability_does() {
    let row = |d: CardDefinition, i: usize| crabomination::server::view::ability_row_text(&d.activated_abilities[i].effect);
    assert_eq!(row(catalog::walking_ballista(), 0), "Deal 1 damage to any target");
    assert_eq!(row(catalog::flying_carpet(), 0), "Target creature gains flying until end of turn");
    assert_eq!(row(catalog::fifty_feet_of_rope(), 0), "Target Wall creature can't block this turn");
    assert_eq!(row(catalog::zombie_assassin(), 0), "Destroy target nonblack creature (can't be regenerated)");
    let ezuri = "Each Elf you control gets +3/+3 until end of turn, then each Elf you control gains trample until end of turn";
    assert_eq!(row(catalog::ezuri_renegade_leader(), 1), ezuri);
    assert_eq!(row(catalog::sol_ring(), 0), "Add {C}{C}");
}

/// CR 602.2b, 107.3a — an activated ability's X is asked for whatever it counts: creatures, counters, life, cards,
/// tapped artifacts. A person's was 0.
#[test]
fn a_person_is_asked_for_an_x_that_is_not_mana() {
    use crabomination::card::CounterType as K;
    let mut g = person(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 0, catalog::sol_ring());
        bury(&mut g, 0, catalog::grizzly_bears());
    }
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let at = |id| Some(perm(id));
    let you = Some(Target::Player(0));
    for (def, i, counters, target, mode, most) in [
        (catalog::krav_the_unredeemed(), 0, None, you, None, 4),
        (catalog::krumar_initiate(), 0, None, None, None, 20),
        (catalog::painbringer(), 0, None, at(theirs), None, 3),
        (catalog::secluded_starforge(), 1, None, at(theirs), None, 3),
        (catalog::dreadship_reef(), 2, Some(K::Storage), None, None, 5),
        (catalog::marath_will_of_the_wild(), 0, Some(K::PlusOnePlusOne), at(theirs), Some(0), 5),
        (catalog::moxite_refinery(), 0, Some(K::Charge), at(theirs), Some(1), 5),
    ] {
        let mut g = g.clone();
        let name = def.name;
        let id = ready(&mut g, 0, def);
        if let Some(kind) = counters {
            g.battlefield_find_mut(id).unwrap().add_counters(kind, 5);
        }
        let act = GameAction::ActivateAbility {
            card_id: id, ability_index: i, target, additional_targets: vec![], x_value: None, mode,
        };
        g.perform_action(act).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        match g.pending_decision.as_ref().map(|d| &d.decision) {
            Some(Decision::ChooseAmount { max, .. }) => assert_eq!(*max, most, "{name}"),
            d => panic!("{name}: {d:?}"),
        }
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Amount(2))).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

/// CR 601.2c — "X target creatures" is castable when there is one, and goes on to X and the other targets.
#[test]
fn a_person_is_offered_a_spell_with_x_targets() {
    for def in [catalog::curse_of_the_swine(), catalog::by_force()] {
        let mut g = person(2);
        let kind = if def.name == "By Force" { catalog::sol_ring } else { catalog::grizzly_bears };
        let id = hand(&mut g, 0, def);
        let at = [ready(&mut g, 1, kind()), ready(&mut g, 1, kind())];
        assert!(g.compute_hand_affordances(0).castable.contains(&id));
        let cast = GameAction::CastSpell {
            card_id: id, target: Some(perm(at[0])), additional_targets: vec![], mode: None, x_value: None,
        };
        g.perform_action(cast).expect("cast");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Amount(2))).expect("X");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(perm(at[1])))).expect("the other");
        drain_stack(&mut g);
        assert!(at.iter().all(|&id| !on_board(&g, id)));
    }
}

/// CR 702.122a — a Vehicle is offered at the crew it has, granted or printed (Kotori, Pilot Prodigy).
#[test]
fn a_person_is_offered_a_granted_crew() {
    let mut g = person(2);
    let ship = ready(&mut g, 0, CardDefinition { keywords: vec![], ..catalog::smugglers_copter() });
    ready(&mut g, 0, catalog::grizzly_bears());
    let row = |g: &GameState| {
        let cv = crabomination::server::view::project(g, 0);
        (cv.battlefield.iter().find(|p| p.id == ship).unwrap().crew_value, cv.crew_ready.contains(&ship))
    };
    assert_eq!(row(&g), (0, false));
    ready(&mut g, 0, catalog::kotori_pilot_prodigy());
    assert_eq!(row(&g), (2, true));
}

/// Underworld Breach on a card of several faces (2020-01-24 ruling): "you choose how you wish to cast it, then pay the
/// appropriate cost … plus exiling three cards", which are the caster's to name.
#[test]
fn a_given_escape_is_for_every_face() {
    let table = |def: CardDefinition| {
        let mut g = person(2);
        ready(&mut g, 0, catalog::underworld_breach());
        let id = bury(&mut g, 0, def);
        let others: Vec<CardId> = (0..4).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
        (g, id, others)
    };
    let gone = |g: &GameState, ids: &[CardId]| ids.iter().filter(|id| g.exile.iter().any(|c| c.id == **id)).count();
    // The right half of a split card, which can escape again.
    let (mut g, fire, others) = table(catalog::fire_ice());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let blue = g.players[0].mana_pool.floating();
    take(&mut g, fire, "Escape Ice", Some(perm(bear)));
    let (from, min, max) = asked(&g);
    assert_eq!((from.len(), min, max), (4, 3, 3));
    pick(&mut g, &others[1..]);
    assert_eq!(blue - g.players[0].mana_pool.floating(), 2, "{{1}}{{U}}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).unwrap().tapped);
    assert_eq!((gone(&g, &others[1..]), gone(&g, &others[..1])), (3, 0));
    assert!(g.players[0].graveyard.iter().any(|c| c.id == fire));
    assert!(ways(&g, fire).is_empty(), "one other card is not three");
    // An Adventure goes on its adventure.
    let (mut g, giant, others) = table(catalog::bonecrusher_giant());
    take(&mut g, giant, "Escape Stomp", Some(Target::Player(1)));
    pick(&mut g, &others[..3]);
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, gone(&g, &others)), (18, 3));
    assert!(g.exile.iter().any(|c| c.id == giant && c.on_adventure));
    // A modal back; a transforming one has no cost to escape for.
    let (mut g, esika, others) = table(catalog::esika_god_of_the_tree());
    take(&mut g, esika, "Escape The Prismatic Bridge", None);
    pick(&mut g, &others[..3]);
    drain_stack(&mut g);
    assert_eq!((name(&g, esika), gone(&g, &others)), ("The Prismatic Bridge", 3));
    let (g, delver, _) = table(catalog::delver_of_secrets());
    assert!(ways(&g, delver).iter().all(|w| !w.label.contains("Escape")));
}

/// A refused escape moves nothing: no mana for the face, or a card named twice.
#[test]
fn a_refused_escape_leaves_the_graveyard_alone() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::underworld_breach());
    let fire = bury(&mut g, 0, catalog::fire_ice());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ice = GameAction::CastSplitRight { card_id: fire, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    flood(&mut g, 0);
    assert!(g.perform_action(ice.clone()).is_err(), "nothing to exile");
    for _ in 0..3 {
        bury(&mut g, 0, catalog::grizzly_bears());
    }
    let before: Vec<CardId> = g.players[0].graveyard.iter().map(|c| c.id).collect();
    g.players[0].mana_pool.empty();
    assert!(g.perform_action(ice.clone()).is_err(), "no mana");
    assert_eq!(g.players[0].graveyard.iter().map(|c| c.id).collect::<Vec<_>>(), before);
    flood(&mut g, 0);
    g.perform_action(ice).unwrap();
    assert_eq!(g.players[0].graveyard.len(), 0, "the other three are the cost, and it is on the stack");
}

/// A pod bot under Underworld Breach escapes what is worth more than the cards it exiles, by whichever face.
#[test]
fn a_bot_escapes_under_underworld_breach() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let plays = |def: CardDefinition, fodder: fn() -> CardDefinition| {
        let mut g = super::cmdr_kit::edh(3);
        g.step = TurnStep::PostCombatMain;
        ready(&mut g, 0, catalog::underworld_breach());
        for _ in 0..4 {
            ready(&mut g, 0, catalog::island());
            ready(&mut g, 0, catalog::mountain());
            bury(&mut g, 0, fodder());
        }
        ready(&mut g, 1, catalog::serra_angel());
        let id = bury(&mut g, 0, def);
        matches!(HeuristicBot::new().next_action(&g, 0), Some(a) if format!("{a:?}").contains(&format!("card_id: {id:?}")))
    };
    assert!(plays(catalog::air_elemental(), catalog::memnite));
    assert!(plays(catalog::brazen_borrower(), catalog::memnite), "Petty Theft on the Angel, or the Borrower");
    assert!(!plays(catalog::memnite(), catalog::air_elemental), "not a Memnite for three Elementals");
}

/// CR 709.3a / 712.11b / 715.3a — "you may cast a [kind of] spell from your graveyard" is for any face that is that kind
/// of spell: Petty Theft under Kess, whose card is a creature's, and no Stomp where a creature spell is wanted.
#[test]
fn a_permission_is_for_every_face_it_names() {
    let theft = |target| move |card_id| GameAction::CastAdventure { card_id, target: Some(target), additional_targets: vec![], mode: None, x_value: None };
    let right = |target| move |card_id| GameAction::CastSplitRight { card_id, target: Some(target), additional_targets: vec![], mode: None, x_value: None };
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::kess_dissident_mage());
    let (borrower, fire) = (bury(&mut g, 0, catalog::brazen_borrower()), bury(&mut g, 0, catalog::fire_ice()));
    flood(&mut g, 0);
    let mut again = g.clone();
    g.perform_action(theft(perm(bear))(borrower)).expect("an instant spell");
    drain_stack(&mut g);
    assert!(g.players[1].has_in_hand(bear));
    let at = g.exile.iter().find(|c| c.id == borrower).map(|c| c.on_adventure);
    assert_eq!(at, Some(true), "{:?}", g.players[0].graveyard.iter().map(|c| c.definition.name).collect::<Vec<_>>());
    assert!(g.perform_action(right(Target::Player(1))(fire)).is_err(), "once each turn");
    // The right half of a split card, exiled as Kess says.
    again.perform_action(right(perm(bear))(fire)).expect("Ice");
    drain_stack(&mut again);
    assert!(again.battlefield_find(bear).unwrap().tapped && again.exile.iter().any(|c| c.id == fire));

    // Karador: creature spells only.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::karador_ghost_chieftain());
    let giant = bury(&mut g, 0, catalog::bonecrusher_giant());
    flood(&mut g, 0);
    assert!(g.perform_action(theft(Target::Player(1))(giant)).is_err());

    // Yawgmoth's Will: anything, as often as there is mana.
    let mut g = pod(2);
    let (giant, esika) = (bury(&mut g, 0, catalog::bonecrusher_giant()), bury(&mut g, 0, catalog::esika_god_of_the_tree()));
    super::cmdr_kit::cast(&mut g, catalog::yawgmoths_will(), &[]);
    flood(&mut g, 0);
    g.perform_action(theft(Target::Player(1))(giant)).expect("Stomp");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
    let bridge = GameAction::CastSpellBack { card_id: esika, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(bridge).expect("the back");
    drain_stack(&mut g);
    assert_eq!(name(&g, esika), "The Prismatic Bridge");
}

/// The client is told of each, and a person's cast through it goes the same way.
#[test]
fn a_person_is_offered_the_buried_faces() {
    let mut g = person(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::kess_dissident_mage());
    let borrower = bury(&mut g, 0, catalog::brazen_borrower());
    take(&mut g, borrower, "Cast Petty Theft", Some(perm(bear)));
    drain_stack(&mut g);
    assert!(g.players[1].has_in_hand(bear));
}

/// Each payment a lent card's face takes is offered where the card is, and keeps the target chosen for it.
#[test]
fn a_person_is_offered_a_lent_cards_payments() {
    let offered = |g: &GameState, id: CardId| ways(g, id).into_iter().map(|w| w.label).collect::<Vec<_>>();
    // Kess, from the graveyard: Capsize bought back is exiled all the same.
    let mut g = person(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::kess_dissident_mage());
    let capsize = bury(&mut g, 0, catalog::capsize());
    take(&mut g, capsize, "Cast with buyback", Some(perm(bear)));
    drain_stack(&mut g);
    assert!(g.players[1].has_in_hand(bear));
    // Future Sight, off the library.
    let mut g = person(2);
    ready(&mut g, 0, catalog::future_sight());
    let burst = g.add_card_to_library(0, catalog::burst_lightning());
    g.players[0].library.retain(|c| c.id == burst);
    flood(&mut g, 0);
    let said = offered(&g, burst);
    assert!(said.iter().any(|l| l.starts_with("Cast kicked") && l.ends_with("top of your library")), "{said:?}");
    take(&mut g, burst, "Cast kicked", Some(Target::Player(1)));
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 16);
}

/// CR 702.172 — a Spree spell is castable for any one of its modes: Requisition Raid with no artifact to destroy.
#[test]
fn a_spree_spell_is_offered_for_its_later_modes() {
    let mut g = person(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let raid = hand(&mut g, 0, catalog::requisition_raid());
    assert!(g.compute_hand_affordances(0).spreeable.contains(&raid));
}

/// A spell is castable if any aim of it is: past the creature whose targeting costs more, and a strive spell at one target.
#[test]
fn a_spell_is_castable_at_the_aim_it_can_afford() {
    let castable = |def: CardDefinition, lands: usize, board: &[(usize, CardDefinition)]| {
        let mut g = pod(2);
        (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
        for (seat, def) in board {
            ready(&mut g, *seat, def.clone());
        }
        (0..lands).for_each(|_| _ = ready(&mut g, 0, catalog::island()));
        let id = hand(&mut g, 0, def);
        g.priority.player_with_priority = 0;
        g.compute_hand_affordances(0).castable.contains(&id)
    };
    let mine = [(0, catalog::grizzly_bears()), (0, catalog::hill_giant()), (1, catalog::serra_angel())];
    assert!(castable(catalog::polymorphous_rush(), 3, &mine), "at one of the two");
    assert!(!castable(catalog::polymorphous_rush(), 2, &mine));
    let taxed = [(1, catalog::icefall_regent()), (0, catalog::grizzly_bears())];
    assert!(castable(catalog::claustrophobia(), 3, &taxed), "the Bears cost nothing more");
    // "Choose two" is asked as it is cast.
    assert!(castable(catalog::cryptic_command(), 4, &mine));
    let mut g = pod(2);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    (0..3).for_each(|_| _ = ready(&mut g, 0, catalog::mountain()));
    ready(&mut g, 1, catalog::serra_angel());
    let command = hand(&mut g, 0, catalog::mishras_command());
    assert!(g.compute_hand_affordances(0).castable.contains(&command));
}

/// CR 903.8 — a commander whose alternative cost is all its owner can pay is offered for it.
#[test]
fn a_commander_is_offered_for_its_other_cost() {
    let mut g = pod(2);
    g.seat_commanders(0, vec![catalog::blitzwing_cruel_tormentor()]);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    (0..4).for_each(|_| _ = ready(&mut g, 0, catalog::swamp()));
    g.players[0].mana_pool.empty();
    let id = g.players[0].command.iter().find(|c| c.definition.name.starts_with("Blitzwing")).unwrap().id;
    assert!(ways(&g, id).iter().any(|w| w.label.starts_with("Cast for") && w.zone == WayZone::Command), "{:?}", ways(&g, id));
}

/// CR 601.2c — "X target creature cards" is that many: the second is not one to decline.
#[test]
fn exactly_x_targets_are_all_asked_for() {
    let mut g = person(2);
    let dead: Vec<CardId> = (0..3).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
    let crypt = hand(&mut g, 0, catalog::shattered_crypt());
    let cast = GameAction::CastSpell { card_id: crypt, target: Some(perm(dead[0])), additional_targets: vec![], mode: None, x_value: Some(2) };
    g.perform_action(cast).unwrap();
    assert_eq!(asked(&g), (dead[1..].to_vec(), 1, 1));
    pick(&mut g, &dead[2..]);
    drain_stack(&mut g);
    assert!(g.players[0].has_in_hand(dead[0]) && g.players[0].has_in_hand(dead[2]));
}

/// CR 601.2g / 106.6 — what the engine could tap for, one who taps their own lands is told to tap for, not that they haven't
/// the mana: Castle Garenbrig's six, for a creature spell.
#[test]
fn mana_the_engine_finds_is_there_for_a_person() {
    let mut g = pod(2);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    ready(&mut g, 0, catalog::castle_garenbrig());
    (0..4).for_each(|_| _ = ready(&mut g, 0, catalog::forest()));
    let titan = hand(&mut g, 0, catalog::primeval_titan());
    let cast = GameAction::CastSpell { card_id: titan, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.compute_hand_affordances(0).castable.contains(&titan));
    assert!(matches!(g.perform_action(cast), Err(crabomination::game::GameError::ManualTapRequired { .. })));
}

/// Each thing that lets a card in the graveyard be cast lists the plain cast of it.
#[test]
fn a_permission_for_the_graveyard_lists_the_card() {
    let listed = |lender: CardDefinition, def: CardDefinition, setup: &dyn Fn(&mut GameState)| {
        let mut g = person(2);
        ready(&mut g, 0, lender);
        setup(&mut g);
        let id = bury(&mut g, 0, def);
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        flood(&mut g, 0);
        crabomination::server::view::project(&g, 0).zone_plays.iter().any(|z| z.card == id)
    };
    assert!(listed(catalog::kess_dissident_mage(), catalog::divination(), &|_| ()));
    assert!(!listed(catalog::kess_dissident_mage(), catalog::grizzly_bears(), &|_| ()));
    assert!(listed(catalog::lurrus_of_the_dream_den(), catalog::grizzly_bears(), &|_| ()));
    assert!(listed(catalog::karador_ghost_chieftain(), catalog::hill_giant(), &|_| ()));
    assert!(listed(catalog::muldrotha_the_gravetide(), catalog::hill_giant(), &|_| ()));
    assert!(listed(catalog::chainer_nightmare_adept(), catalog::hill_giant(), &|g| {
        g.players[0].graveyard_creature_cast_turn = Some(g.turn_number);
    }));
}

/// "Choose one or both" is castable for the half of it that can be: Markov Retribution with no Vampire.
#[test]
fn a_modal_spell_is_castable_for_any_of_its_modes() {
    let mut g = person(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let id = hand(&mut g, 0, catalog::markov_retribution());
    assert!(g.compute_hand_affordances(0).castable.contains(&id));
}

/// CR 601.2c: an ability of a buried card at "X target creatures" is offered to a person, and "X can't be 0" is asked of one there too.
#[test]
fn a_buried_ability_with_x_targets_is_offered() {
    let offered = |mana: u32, creatures: usize| {
        let mut g = person(2);
        g.players[0].mana_pool = Default::default();
        for _ in 0..mana { ready(&mut g, 0, catalog::swamp()); }
        for _ in 0..creatures { ready(&mut g, 1, catalog::grizzly_bears()); }
        let id = bury(&mut g, 0, catalog::rot_curse_rakshasa());
        crabomination::server::view::project(&g, 0).activatable_graveyard.contains(&(id, 0))
    };
    assert!(offered(3, 1) && offered(4, 3) && !offered(1, 1));
}

/// CR 606.3, 601.2c: "−X: return target creature card with mana value X" is offered where only a dearer card than X = 0 is there.
#[test]
fn a_loyalty_ability_that_names_x_is_offered() {
    let offered = |corpse: Option<CardDefinition>| {
        let mut g = person(2);
        let sorin = ready(&mut g, 0, catalog::sorin_vengeful_bloodlord());
        if let Some(d) = corpse { bury(&mut g, 0, d); }
        crabomination::server::view::project(&g, 0).activatable_loyalty.iter().filter(|(id, _)| *id == sorin).count()
    };
    // +2 always; the −X with a creature card he has the loyalty for.
    assert_eq!([None, Some(catalog::grizzly_bears()), Some(catalog::craw_wurm())].map(offered), [1, 2, 1]);
}

/// CR 606.1: Kaito's loyalty abilities are offered on the turn he is a creature and no planeswalker.
#[test]
fn a_ninja_keeps_his_loyalty_abilities() {
    let mut g = person(2);
    let kaito = ready(&mut g, 0, catalog::kaito_bane_of_nightmares());
    assert!(!g.computed_permanent(kaito).unwrap().card_types().contains(&crabomination::card::CardType::Planeswalker));
    let offered = g.compute_hand_affordances(0).activatable_loyalty;
    assert!(offered.contains(&(kaito, 0)) && offered.contains(&(kaito, 1)));
}

/// CR 702.34a: a flashback, or a harmonize, lent until end of turn is offered to a person with its cost (Snapcaster Mage, Songcrafter Mage).
#[test]
fn a_lent_flashback_is_offered() {
    use crabomination::effect::{Effect, Selector};
    let mut g = person(2);
    let mage = ready(&mut g, 0, catalog::snapcaster_mage());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let shown = |g: &GameState| {
        let v = crabomination::server::view::project(g, 0);
        let card = v.players[0].graveyard.iter().find(|c| c.id == bolt).unwrap().clone();
        (v.castable_graveyard.contains(&bolt), card.flashback_cost.map(|c| c.cmc()))
    };
    assert_eq!(shown(&g), (false, None));
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![bolt]) }, mage, 0);
    assert_eq!(shown(&g), (true, Some(1)));
}

/// CR 107.3a: a spell whose X can't be 0 is offered with the mana for X = 1, and without it not.
#[test]
fn a_spell_with_no_x_of_zero_is_offered() {
    let offered = |lands: usize| {
        let mut g = person(2);
        g.players[0].mana_pool = Default::default();
        for i in 0..lands { ready(&mut g, 0, if i == 0 { catalog::island() } else { catalog::swamp() }); }
        let id = hand(&mut g, 0, catalog::mind_grind());
        crabomination::server::view::project(&g, 0).castable_hand.contains(&id)
    };
    assert_eq!((offered(2), offered(3)), (false, true));
}

/// CR 601.2c: "target creature with mana value X" reaches a token at X = 0.
#[test]
fn an_x_of_zero_is_an_x() {
    let mut g = person(2);
    let bearer = ready(&mut g, 0, catalog::plaguebearer());
    ready(&mut g, 1, catalog::ornithopter());
    assert!(g.compute_hand_affordances(0).activatable_abilities.contains(&(bearer, 0)));
    // Osgir's X is the mana value of what is there to exile.
    let osgir = ready(&mut g, 0, catalog::osgir_the_reconstructor());
    let offers = |g: &GameState| g.compute_hand_affordances(0).activatable_abilities.contains(&(osgir, 1));
    assert!(!offers(&g));
    bury(&mut g, 0, catalog::mind_stone());
    assert!(offers(&g));
    // And "tap X untapped artifacts" is one to be named where none does nothing.
    let forge = ready(&mut g, 0, catalog::secluded_starforge());
    assert!(!g.compute_hand_affordances(0).activatable_abilities.contains(&(forge, 1)));
    ready(&mut g, 0, catalog::sol_ring());
    assert!(g.compute_hand_affordances(0).activatable_abilities.contains(&(forge, 1)));
}

/// CR 115.1: Twinning Staff and Mirrorpool copy a spell of yours on the stack: offered then, and aimed at no card that isn't there.
#[test]
fn a_copier_is_offered_with_a_spell_to_copy() {
    for (d, index) in [(catalog::twinning_staff(), 0), (catalog::mirrorpool(), 1)] {
        let mut g = person(2);
        let copier = ready(&mut g, 0, d);
        g.battlefield_find_mut(copier).unwrap().tapped = false;
        bury(&mut g, 0, catalog::lightning_bolt());
        let offers = |g: &GameState| g.compute_hand_affordances(0).activatable_abilities.contains(&(copier, index));
        assert!(!offers(&g));
        let bolt = hand(&mut g, 0, catalog::lightning_bolt());
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
        flood(&mut g, 0);
        assert!(offers(&g), "{index}");
    }
}

/// CR 601.3e: what Sen Triplets and Xanathar let you play is offered, a land and a spell, and no more of their hand once the turn is over.
#[test]
fn an_opponents_hand_and_library_are_offered() {
    use crabomination::effect::{Effect, PlayerRef};
    let mut g = person(3);
    let source = ready(&mut g, 0, catalog::sol_ring());
    let (land, bear) = (hand(&mut g, 1, catalog::forest()), hand(&mut g, 1, catalog::grizzly_bears()));
    let top = on_top(&mut g, 2, catalog::hill_giant());
    let zones = |g: &GameState| [land, bear, top].map(|id| ways(g, id).first().map(|w| w.zone));
    assert_eq!(zones(&g), [None; 3]);
    let of = |n| PlayerRef::Seat(n);
    resolve(&mut g, &Effect::MayPlayHandOfThisTurn { who: of(1) }, source, 0);
    resolve(&mut g, &Effect::MayPlayLibraryTopOfThisTurn { who: of(2) }, source, 0);
    assert_eq!(zones(&g), [Some(WayZone::TheirHand), Some(WayZone::TheirHand), Some(WayZone::TheirLibrary)]);
    take(&mut g, bear, "Cast it", None);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// CR 903.8, 118.9: a commander is offered for a cost something gives it, by each card that pays it.
#[test]
fn a_commander_is_offered_for_a_lent_cost() {
    let mut g = person(2);
    let chief = g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()])[0];
    let white = hand(&mut g, 0, catalog::serra_angel());
    hand(&mut g, 0, catalog::grizzly_bears());
    let labels = |g: &GameState| ways(g, chief).into_iter().map(|w| w.label).collect::<Vec<_>>();
    assert_eq!(labels(&g), Vec::<String>::new());
    ready(&mut g, 1, catalog::dream_halls());
    let said = labels(&g);
    assert_eq!(said, ["Cast it: Discard a white card"]);
    take(&mut g, chief, "Discard", None);
    if g.pending_decision.is_some() {
        pick(&mut g, &[white]);
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(chief).is_some() && in_graveyard(&g, 0, white));
}

/// CR 601.3e: Coram's milled cards are offered out of every graveyard, lands with the spells.
#[test]
fn what_coram_digs_up_is_offered() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = person(2);
    let coram = ready(&mut g, 0, catalog::coram_the_undertaker());
    let old = bury(&mut g, 1, catalog::forest());
    let (bear, land) = (on_top(&mut g, 1, catalog::grizzly_bears()), on_top(&mut g, 1, catalog::forest()));
    let mine = on_top(&mut g, 0, catalog::forest());
    for (who, n) in [(PlayerRef::Seat(1), 2), (PlayerRef::Seat(0), 1)] {
        resolve(&mut g, &Effect::Mill { who: Selector::Player(who), amount: Value::Const(n) }, coram, 0);
    }
    let offered = |id| !ways(&g, id).is_empty() || g.compute_hand_affordances(0).zone_plays.iter().any(|z| z.card == id);
    assert_eq!([old, bear, land, mine].map(offered), [false, true, true, true]);
    let mut h = g.clone();
    take(&mut h, land, "Play it", None);
    assert_eq!(h.battlefield_find(land).unwrap().controller, 0);
}

/// A buried card with two things to do has a row for each: a flashback under Underworld Breach, Uro under Muldrotha, an embalm
/// under Varolz. With one, none: the click on it is that.
#[test]
fn a_buried_card_lists_each_thing_it_can_do() {
    let rows = |lender: Option<CardDefinition>, def: CardDefinition| {
        let mut g = person(2);
        if let Some(l) = lender { ready(&mut g, 0, l); }
        ready(&mut g, 0, catalog::grizzly_bears());
        let id = bury(&mut g, 0, def);
        for _ in 0..5 { bury(&mut g, 0, catalog::ornithopter()); }
        flood(&mut g, 0);
        ways(&g, id).into_iter().map(|w| w.label.split([' ', ':', ',']).next().unwrap_or_default().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(rows(Some(catalog::underworld_breach()), catalog::faithless_looting()), ["Flashback", "Escape"]);
    assert_eq!(rows(Some(catalog::muldrotha_the_gravetide()), catalog::uro()), ["Escape", "Cast"]);
    assert_eq!(rows(Some(catalog::varolz_the_scar_striped()), catalog::angel_of_sanctions()).len(), 2);
    assert!(rows(None, catalog::faithless_looting()).is_empty());
}
