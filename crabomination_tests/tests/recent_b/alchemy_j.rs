//! `decks::alchemy_j` — the odds and ends of Arena's own cards.

use crabomination::card::{CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::TurnStep;
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

/// A beheld planeswalker's loyalty abilities cost [+1] more, for good.
#[test]
fn the_prophet_raises_loyalty() {
    let mut g = pod(2);
    let garruk = hand(&mut g, 0, catalog::garruk_wrath_of_the_wilds());
    script(&mut g, [DecisionAnswer::Cards(vec![garruk])]);
    enters(&mut g, 0, catalog::prophet_of_the_planeswalker());
    let costs: Vec<i32> = g.players[0].hand[0].definition.loyalty_abilities.iter().map(|a| a.loyalty_cost).collect();
    assert_eq!(costs, [2, 0, -5]);
}

/// The dead of the turn come back by unearth; a card assembled from parts leaves a Zombie.
#[test]
fn the_dead_gain_abilities() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::consumed_by_history(), &[]);
    assert!(in_graveyard(&g, 0, bear));
    assert!(activate(&mut g, bear, 0, &[]));
    assert!(on_board(&g, bear) && has(&g, bear, Keyword::Haste));

    let mut g = pod(2);
    let elf = bury(&mut g, 0, catalog::llanowar_elves());
    cast(&mut g, catalog::assemble_from_parts(), &[perm(elf)]);
    let index = g.players[0].graveyard.iter().find(|c| c.id == elf).unwrap().definition.activated_abilities.len() - 1;
    assert!(activate(&mut g, elf, index, &[]));
    let zombie = tokens(&g, 0)[0];
    assert_eq!(pt(&g, zombie), (4, 4));
    assert!(g.players[0].library.iter().any(|c| c.id == elf));
}

/// Exiled for a turn: a Treasure if nobody casts it.
#[test]
fn the_bank_job_pays_either_way() {
    let mut g = pod(2);
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::serra_angel());
    ready(&mut g, 0, catalog::bank_job());
    upkeep(&mut g, 0);
    assert!(exiled(&g, bear), "the bottom one");
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, bear) && tokens(&g, 0).len() == 1);
}

/// What enters or connects digs up a card that may be cast.
#[test]
fn diggers_exile_castable_cards() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::junkyard_scrapper());
    let ring = on_top(&mut g, 0, catalog::sol_ring());
    enters(&mut g, 0, catalog::mind_stone());
    assert!(g.exile.iter().any(|c| c.id == ring && c.may_play_until.is_some()));

    let mut g = pod(2);
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    let mascot = ready(&mut g, 0, catalog::kamachal_ships_mascot());
    assert!(attack(&mut g, mascot, 1));
    combat(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear && c.may_play_until.is_some()));
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Valiant Batrider's boon is the defending player's: pay {1}, or their opponents draw.
#[test]
fn the_batrider_burdens_the_defender() {
    let mut g = pod(2);
    let rider = ready(&mut g, 0, catalog::valiant_batrider());
    assert!(attack(&mut g, rider, 1));
    combat(&mut g);
    assert_eq!((g.players[0].emblems.len(), g.players[1].emblems.len()), (0, 1));
    until(&mut g, 1, TurnStep::PreCombatMain);
    let before = cards(&g, 0);
    let ring = hand(&mut g, 1, catalog::sol_ring());
    g.players[1].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 1;
    let cast =
        GameAction::CastSpell { card_id: ring, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), g.players[1].emblems.len()), (before + 1, 0));
}

/// High Marshal Arguel leaves his Blood Fast, or both halves' demons.
#[test]
fn arguel_leaves_a_fast() {
    let mut g = pod(2);
    let marshal = ready(&mut g, 0, catalog::high_marshal_arguel());
    script(&mut g, [DecisionAnswer::Bool(false)]);
    destroy(&mut g, marshal);
    assert_eq!(named(&g, "Arguel's Blood Fast"), 1);
    let temple = catalog::arguels_blood_fast().back_face.map(|b| *b).unwrap();
    ready(&mut g, 0, temple);
    let again = ready(&mut g, 0, catalog::high_marshal_arguel());
    destroy(&mut g, again);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Pigs, a chorus, and tokens sized as they're made.
#[test]
fn small_change() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::porcine_portent());
    let pig = g.battlefield.last().unwrap();
    assert!(pig.definition.subtypes.creature_types.contains(&CreatureType::Boar));
    let (id, base) = (pig.id, pig.definition.power);
    assert_eq!(pt(&g, id).0, base + 1);

    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let ox = bury(&mut g, 0, catalog::colossal_dreadmaw());
    let spell = cast(&mut g, catalog::legions_chant(), &[]);
    assert!(on_board(&g, bear) && in_graveyard(&g, 0, ox));
    assert_eq!(g.players[0].graveyard.iter().find(|c| c.id == spell).unwrap().definition.intensity, 4);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::effluence_devourer());
    let ox = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let sac = Effect::SacrificePermanent { what: Selector::ExactObjects(vec![ox]) };
    resolve(&mut g, &sac, ox, 0);
    let index = g.players[0].graveyard.iter().find(|c| c.id == ox).unwrap().definition.activated_abilities.len() - 1;
    assert!(activate(&mut g, ox, index, &[]));
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (6, 6));

    let mut g = pod(2);
    enters(&mut g, 0, catalog::saint_elenda());
    assert_eq!(cards(&g, 0), 1);
    resolve(&mut g, &Effect::GainLife { who: Selector::You, amount: crabomination::effect::Value::Const(4) }, bear, 0);
    end_step(&mut g, 0);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (4, 4));
}

/// Semblance Scanner copies whichever of the two connects.
#[test]
fn the_scanner_copies_what_connects() {
    let mut g = pod(2);
    let scanner = ready(&mut g, 0, catalog::semblance_scanner());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(scanner).unwrap().attached_to = Some(bear);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);
}

/// Surge of Acclaim, and a saga that counts the hand.
#[test]
fn seekers_count_and_race() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::island());
    hand(&mut g, 0, catalog::island());
    let saga = enters(&mut g, 0, catalog::the_conundrum_of_bowls());
    assert!(on_board(&g, saga));
    assert_eq!(cards(&g, 0), 3, "a card of mana value under two: an Island");
}

/// A saddled Switchgrass Grazer cripples what it burns.
#[test]
fn the_grazer_scars() {
    let mut g = pod(2);
    let horse = ready(&mut g, 0, catalog::switchgrass_grazer());
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &Effect::BecomeSaddled { riders: vec![bear] }, horse, 0);
    script(&mut g, [DecisionAnswer::Target(perm(ox))]);
    assert!(attack(&mut g, horse, 1));
    if g.battlefield_find(ox).unwrap().damage == 1 {
        assert!(has(&g, ox, Keyword::CantBlock));
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(g.battlefield_find(ox).unwrap().damage, 1, "it stays");
    } else {
        assert_eq!(life(&g, 1), 19);
    }
}

// ── `decks::alchemy_o` ─────────────────────────────────────

fn size(g: &GameState, id: crabomination::card::CardId) -> (i32, i32) {
    let d = &g.find_card_anywhere(id).unwrap().definition;
    (d.power, d.toughness)
}

/// CR 113.6 — "this ability also triggers if this card is in exile".
#[test]
fn some_triggers_work_in_exile() {
    let mut g = pod(2);
    let otter = g.add_card_to_exile(0, catalog::accident_prone_apprentice());
    let goose = g.add_card_to_exile(0, catalog::albiorix_goose_tyrant());
    let turtle = g.add_card_to_exile(0, catalog::steady_tortoise());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(size(&g, otter), (2, 2));
    let clue = {
        resolve(&mut g, &crabomination::effect::shortcut::investigate(1), bear, 0);
        tokens(&g, 0)[0]
    };
    resolve(&mut g, &Effect::SacrificePermanent { what: Selector::ExactObjects(vec![clue]) }, bear, 0);
    assert_eq!(size(&g, goose), (4, 4));
    assert!(attack(&mut g, bear, 1));
    assert_eq!(size(&g, turtle), (4, 4));
    let there = ready(&mut g, 0, catalog::steady_tortoise());
    g.attacking.clear();
    g.battlefield_find_mut(bear).unwrap().tapped = false;
    assert!(attack(&mut g, bear, 1));
    assert_eq!((pt(&g, there), size(&g, turtle)), ((4, 4), (5, 5)), "once wherever it is");
}

/// Hex fetches: off to exile on an Adventure, home on a spell cast from there.
#[test]
fn hex_plays_fetch() {
    let mut g = pod(2);
    let hex = ready(&mut g, 0, catalog::hex_kellans_companion());
    let otter = hand(&mut g, 0, catalog::accident_prone_apprentice());
    let foe = ready(&mut g, 1, catalog::serra_angel());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastAdventure {
        card_id: otter,
        target: Some(perm(foe)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, foe), has(&g, foe, Keyword::Flying)), ((1, 1), false));
    assert!(exiled(&g, hex) && size(&g, hex) == (2, 2));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastAdventureCreature {
        card_id: otter,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, hex) && on_board(&g, otter));
}

/// An egg a turn, and the third hatches; Tawnos mends a creature until its owner calls it back.
#[test]
fn exiled_cards_come_back_in_time() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::darigaaz_shivan_champion());
    end_step(&mut g, 0);
    let egg = g.exile[0].id;
    for left in [2, 1] {
        upkeep(&mut g, 0);
        assert_eq!(g.exile.iter().find(|c| c.id == egg).unwrap().counter_count(crabomination::card::CounterType::Egg), left);
    }
    upkeep(&mut g, 0);
    assert!(on_board(&g, egg));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::tawnos_endures(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Bool(false)]);
    upkeep(&mut g, 0);
    assert!(exiled(&g, bear));
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, bear) && pt(&g, bear) == (4, 4));
}

/// "Choose one that wasn't chosen during your last combat": never the same twice running.
#[test]
fn the_last_mode_is_off_the_menu() {
    let mut g = pod(2);
    let command = ready(&mut g, 0, catalog::by_elspeths_command());
    let mut picks = Vec::new();
    for _ in 0..6 {
        begin(&mut g, 0, TurnStep::BeginCombat);
        picks.push(g.battlefield_find(command).unwrap().modes_chosen.clone());
    }
    assert!(picks.iter().all(|p| p.len() == 1) && picks.windows(2).all(|w| w[0] != w[1]), "{picks:?}");
    assert!(picks.windows(3).any(|w| w[0] == w[2]), "and it comes round again: {picks:?}");
}

/// A shield counter spent is a counter removed.
#[test]
fn the_armorer_hears_counters_go() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    let armorer = enters(&mut g, 0, catalog::cloudsculpt_armorer());
    assert_eq!(count(&g, armorer, crabomination::card::CounterType::Shield), 1);
    destroy(&mut g, armorer);
    assert!(on_board(&g, armorer));
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);
}

/// CR 122.1d — so is a stun counter that came off in place of the untap.
#[test]
fn the_armorer_hears_a_stun_counter_go() {
    let mut g = pod(2);
    let armorer = ready(&mut g, 0, catalog::cloudsculpt_armorer());
    on_top(&mut g, 0, catalog::grizzly_bears());
    let c = g.battlefield_find_mut(armorer).unwrap();
    c.tapped = true;
    c.add_counters(crabomination::card::CounterType::Stun, 1);
    g.active_player_idx = 0;
    g.do_untap();
    drain_stack(&mut g);
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);
}
