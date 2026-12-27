//! Judge questions, fifty-third part: cards everybody has played, asked about for the first time here.

use crabomination::card::{CardType, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn mills(g: &mut GameState, seat: usize, k: i32) {
    resolve(g, &Effect::Mill { who: Selector::You, amount: Value::Const(k) }, crabomination::card::CardId(0), seat);
}

fn library(g: &GameState, seat: usize) -> usize {
    g.players[seat].library.len()
}

fn shelved(g: &GameState, seat: usize, id: crabomination::card::CardId) -> bool {
    g.players[seat].library.iter().any(|c| c.id == id)
}

/// Two triggers when it dies, one when it is milled.
#[test]
fn a_worldspine_wurm_goes_back_twice() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::worldspine_wurm());
    destroy(&mut g, wurm);
    assert_eq!((tokens(&g, 0).len(), shelved(&g, 0, wurm)), (3, true));
    let mut g = pod(2);
    let wurm = on_top(&mut g, 0, catalog::worldspine_wurm());
    mills(&mut g, 0, 1);
    assert_eq!((tokens(&g, 0).len(), shelved(&g, 0, wurm)), (0, true));
}

/// Nexus never touches the graveyard: it resolves, is countered and is milled into the library.
#[test]
fn a_nexus_is_never_buried() {
    let mut g = pod(2);
    let nexus = cast(&mut g, catalog::nexus_of_fate(), &[]);
    assert!(shelved(&g, 0, nexus) && g.players[0].graveyard.is_empty());
    let spell = announce(&mut g, 0, catalog::nexus_of_fate(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(spell)]);
    assert!(shelved(&g, 0, spell));
    let milled = on_top(&mut g, 0, catalog::nexus_of_fate());
    mills(&mut g, 0, 1);
    assert!(shelved(&g, 0, milled) && g.players[0].graveyard.is_empty());
}

/// A discarded Nexus was still discarded: Megrim and Waste Not hear it, and "that player" is still its owner.
#[test]
fn a_nexus_discarded() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::megrim());
    ready(&mut g, 0, catalog::waste_not());
    let nexus = hand(&mut g, 1, catalog::nexus_of_fate());
    let had = cards(&g, 0);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), cards(&g, 0)), (18, had + 1));
    assert!(shelved(&g, 1, nexus));
}

/// Waste Not sees each card for what it is; a creature that is also an artifact is a creature.
#[test]
fn a_waste_not_by_type() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::waste_not());
    hand(&mut g, 1, catalog::ornithopter());
    hand(&mut g, 1, catalog::dryad_arbor());
    let had = cards(&g, 0);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    // The Arbor is a creature card and a land card: a Zombie each, and {B}{B}.
    assert_eq!((tokens(&g, 0).len(), cards(&g, 0)), (2, had));
}

/// Rain of Gore turns your own gain, not what somebody else gives you.
#[test]
fn a_rain_of_gore() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rain_of_gore());
    enters(&mut g, 0, catalog::thragtusk());
    assert_eq!(life(&g, 0), 15);
    let beast = of_name(&g, "Thragtusk")[0];
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(beast)]);
    assert_eq!(life(&g, 0), 10);
}

/// Swords on an opponent's creature: the spell's controller isn't the one gaining.
#[test]
fn a_rain_of_gore_spares_a_gift() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rain_of_gore());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(bears)]);
    assert_eq!(life(&g, 1), 22);
}

#[test]
fn a_false_cure() {
    let mut g = pod(2);
    cast(&mut g, catalog::false_cure(), &[]);
    gains(&mut g, 1, 3);
    gains(&mut g, 0, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (19, 17));
}

/// The Archfiend doubles what was lost, not what was lost less what was gained; each end step counts its own turn.
#[test]
fn an_archfiend_of_despair() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::archfiend_of_despair());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    gains(&mut g, 1, 5);
    assert_eq!(life(&g, 1), 17);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (20, 14, 20));
    until(&mut g, 1, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 14);
}

/// Mana Drain pays out in your next main phase; a spell that can't be countered still pays.
#[test]
fn a_mana_drain_pays_anyway() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let verdict = announce(&mut g, 1, catalog::carnage_tyrant(), &[]);
    let drain = hand(&mut g, 0, catalog::mana_drain());
    assert!(cast_x(&mut g, drain, &[perm(verdict)], None, None));
    assert!(on_board(&g, verdict));
    g.players[0].mana_pool.empty();
    until(&mut g, 0, TurnStep::PreCombatMain);
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 6);
}

/// CR 202.3e — the drained spell's X counts.
#[test]
fn a_mana_drain_counts_x() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let blaze = announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(4));
    cast(&mut g, catalog::mana_drain(), &[perm(blaze)]);
    g.players[0].mana_pool.empty();
    until(&mut g, 0, TurnStep::PreCombatMain);
    drain_stack(&mut g);
    assert_eq!((g.players[0].mana_pool.total(), life(&g, 0)), (5, 20));
}

/// Half a library, twice, is all of it; a second Bruvac is the legend rule's.
#[test]
fn a_bruvac_cacophony() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::bruvac_the_grandiloquent());
    let card_id = hand(&mut g, 0, catalog::maddening_cacophony());
    cast_x(&mut g, card_id, &[], None, None);
    assert_eq!((library(&g, 1), library(&g, 2), library(&g, 0)), (0, 0, 10));
}

/// Guildmage and Mindcrank: one card milled is the whole library, a life each.
#[test]
fn a_mindcrank_turns() {
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::duskmantle_guildmage());
    ready(&mut g, 0, catalog::mindcrank());
    assert!(activate(&mut g, mage, 0, &[]));
    mills(&mut g, 1, 1);
    assert_eq!((library(&g, 1), life(&g, 1)), (0, 10));
}

/// CR 701.12c — the Tree has 14 with a counter on it: that is what is exchanged, and the counter stays on the new number.
#[test]
fn a_tree_of_perdition_with_a_counter() {
    let mut g = pod(2);
    let tree = ready(&mut g, 0, catalog::tree_of_perdition());
    plus(&mut g, tree, 1);
    assert!(activate(&mut g, tree, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), pt(&g, tree)), (14, (1, 21)));
}

/// A life total that can't change isn't exchanged (CR 119.7, 701.12).
#[test]
fn a_tree_and_an_emperion() {
    let mut g = pod(2);
    let tree = ready(&mut g, 0, catalog::tree_of_perdition());
    ready(&mut g, 1, catalog::platinum_emperion());
    activate(&mut g, tree, 0, &[Target::Player(1)]);
    assert_eq!((life(&g, 1), pt(&g, tree)), (20, (0, 13)));
}

/// The Cat Brimaz brings was never declared: Hellrider hears two attackers.
#[test]
fn a_hellrider_beside_brimaz() {
    let mut g = pod(2);
    let rider = ready(&mut g, 0, catalog::hellrider());
    let cat = ready(&mut g, 0, catalog::brimaz_king_of_oreskos());
    assert!(attack_all(&mut g, &[(rider, 1), (cat, 1)]));
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (18, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 18 - 3 - 3 - 1);
}

/// Two Rabblemasters send each other in.
#[test]
fn a_pair_of_rabblemasters() {
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::goblin_rabblemaster());
    assert!(attack_all(&mut g.clone(), &[]));
    let b = ready(&mut g, 0, catalog::goblin_rabblemaster());
    assert!(!attack_all(&mut g.clone(), &[(a, 1)]));
    assert!(attack_all(&mut g, &[(a, 1), (b, 1)]));
    assert_eq!((pt(&g, a), pt(&g, b)), ((3, 2), (3, 2)));
}

/// Mirror Entity: a creature that comes later keeps its size; at zero they all die, itself too, bar what has a counter.
#[test]
fn a_mirror_entity() {
    let mut g = pod(2);
    let entity = ready(&mut g, 0, catalog::mirror_entity());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bears, 1);
    assert!(activate_x(&mut g, entity, 0, &[], Some(5), None));
    let late = ready(&mut g, 0, catalog::memnite());
    assert_eq!((pt(&g, entity), pt(&g, angel), pt(&g, bears), pt(&g, late)), ((5, 5), (5, 5), (6, 6), (1, 1)));
    assert!(activate_x(&mut g, entity, 0, &[], Some(0), None));
    assert!(!on_board(&g, entity) && !on_board(&g, angel) && !on_board(&g, late));
    assert_eq!(pt(&g, bears), (1, 1));
}

/// Craterhoof counts itself and what is there as it resolves.
#[test]
fn a_craterhoof_counts_itself() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let hoof = enters(&mut g, 0, catalog::craterhoof_behemoth());
    let late = ready(&mut g, 0, catalog::memnite());
    assert_eq!((pt(&g, bears), pt(&g, hoof), pt(&g, late)), ((4, 4), (7, 7), (1, 1)));
}

/// Voice of Resurgence: an opponent's spell in your turn, not in theirs; the token counts creatures as they come and go.
#[test]
fn a_voice_of_resurgence() {
    let mut g = pod(2);
    let voice = ready(&mut g, 0, catalog::voice_of_resurgence());
    cast_by(&mut g, 1, catalog::opt(), &[]);
    let token = tokens(&g, 0)[0];
    assert_eq!(pt(&g, token), (2, 2));
    destroy(&mut g, voice);
    assert_eq!((tokens(&g, 0).len(), pt(&g, token)), (2, (2, 2)));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::voice_of_resurgence());
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert!(tokens(&g, 0).is_empty());
}

/// CR 702.4c/d — double strike gained after the first-strike damage: a first striker hits again, a plain creature once.
#[test]
fn a_battle_rage_between_the_blows() {
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::white_knight());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(knight, 1), (bears, 1)]));
    until(&mut g, 0, TurnStep::FirstStrikeDamage);
    assert_eq!(life(&g, 1), 18);
    cast(&mut g, catalog::temur_battle_rage(), &[perm(knight)]);
    cast(&mut g, catalog::temur_battle_rage(), &[perm(bears)]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 18 - 2 - 2);
}

/// Five Vampires, fresh or not: the cost has no {T} in it.
#[test]
fn a_captivating_vampire() {
    let mut g = pod(2);
    let lord = g.add_card_to_battlefield(0, catalog::captivating_vampire());
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::vampire_nighthawk());
    }
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, lord, 0, &[perm(angel)]));
    assert_eq!((g.battlefield_find(angel).unwrap().controller, pt(&g, angel)), (0, (5, 5)));
    assert!(!activate(&mut g, lord, 0, &[perm(angel)]));
}

/// Regent: the counters are the damage dealt to the player, not what the blockers soaked up.
#[test]
fn a_necropolis_regent() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::necropolis_regent());
    let wurm = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(wurm, 1)], &[(bears, wurm)]);
    assert_eq!((life(&g, 1), count(&g, wurm, CounterType::PlusOnePlusOne)), (16, 4));
}

/// The Rack counts the chosen player's hand as it resolves; four cards is nothing, not a gift.
#[test]
fn a_rack_counts() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::the_rack());
    hand(&mut g, 1, catalog::island());
    upkeep(&mut g, 1);
    assert_eq!(life(&g, 1), 18);
    for _ in 0..3 {
        hand(&mut g, 1, catalog::island());
    }
    upkeep(&mut g, 1);
    assert_eq!(life(&g, 1), 18);
}

/// With an empty hand nothing can be discarded, so five life it is; the spell resolves after.
#[test]
fn a_painful_quandary() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::painful_quandary());
    g.players[1].hand.clear();
    cast_by(&mut g, 1, catalog::life_burst(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 19);
}

/// The Monument takes a creature, or itself when there is none.
#[test]
fn an_eldrazi_monument() {
    let mut g = pod(2);
    let rock = ready(&mut g, 0, catalog::eldrazi_monument());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, bears, Keyword::Indestructible) && flying(&g, bears));
    upkeep(&mut g, 0);
    assert!(!on_board(&g, bears) && on_board(&g, rock));
    upkeep(&mut g, 0);
    assert!(!on_board(&g, rock));
}

/// The Shield reads the color its creature is now.
#[test]
fn a_shield_reads_colors() {
    let mut g = pod(2);
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::shield_of_the_oversoul(), &[perm(finks)]);
    cast(&mut g, catalog::shield_of_the_oversoul(), &[perm(bears)]);
    assert_eq!((pt(&g, finks), flying(&g, finks), has(&g, finks, Keyword::Indestructible)), ((5, 4), true, true));
    assert_eq!((pt(&g, bears), flying(&g, bears), has(&g, bears, Keyword::Indestructible)), ((3, 3), false, true));
    ready(&mut g, 0, catalog::celestial_dawn());
    assert_eq!((pt(&g, bears), flying(&g, bears), has(&g, bears, Keyword::Indestructible)), ((3, 3), true, false));
}

/// Protection from creatures: unblockable by them, unhurt by them, and out of reach of a creature's own ability.
#[test]
fn a_spirit_mantle() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::spirit_mantle(), &[perm(bears)]);
    let wall = ready(&mut g, 1, catalog::serra_angel());
    let tim = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(!activate_by(&mut g, 1, tim, 0, &[perm(bears)]));
    g.priority.player_with_priority = 0;
    assert!(attack(&mut g, bears, 1));
    assert!(!block(&mut g, &[(wall, bears)]));
}

/// Savra: a creature both black and green is both.
#[test]
fn a_savra_offering() {
    let mut g = pod(3);
    let savra = ready(&mut g, 0, catalog::savra_queen_of_the_golgari());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 2, catalog::grizzly_bears());
    let altar = ready(&mut g, 0, catalog::ashnods_altar());
    script(&mut g, [yes(), yes()]);
    let _ = altar;
    let sac = Effect::SacrificePermanent { what: Selector::This };
    resolve(&mut g, &sac, savra, 0);
    assert_eq!(life(&g, 0), 20);
    assert!(!on_board(&g, a) && !on_board(&g, b));
}

/// The Beetle hears every player's sacrifice; three are three.
#[test]
fn a_mortician_beetle() {
    let mut g = pod(3);
    let beetle = ready(&mut g, 0, catalog::mortician_beetle());
    let mazirek = ready(&mut g, 0, catalog::mazirek_kraul_death_priest());
    ready(&mut g, 1, catalog::memnite());
    ready(&mut g, 2, catalog::memnite());
    script(&mut g, [yes(), yes(), yes()]);
    // Seat 0 has an Ornithopter to spare.
    ready(&mut g, 0, catalog::ornithopter());
    enters(&mut g, 0, catalog::fleshbag_marauder());
    assert_eq!(count(&g, beetle, CounterType::PlusOnePlusOne), 6);
    assert_eq!(count(&g, mazirek, CounterType::PlusOnePlusOne), 3);
}

/// Plaguecrafter: only a player with nothing to sacrifice discards, a planeswalker will do, and it may be itself.
#[test]
fn a_plaguecrafter() {
    let mut g = pod(3);
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    hand(&mut g, 1, catalog::island());
    hand(&mut g, 2, catalog::island());
    let crafter = enters(&mut g, 0, catalog::plaguecrafter());
    assert!(!on_board(&g, crafter) && !on_board(&g, jace));
    assert_eq!((cards(&g, 1), cards(&g, 2)), (1, 0));
}

/// Tergrid takes what an opponent sacrifices or discards, a land too; not a token, not an instant.
#[test]
fn a_tergrid() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tergrid_god_of_fright());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 0);
    let isle = hand(&mut g, 1, catalog::island());
    let opt = hand(&mut g, 1, catalog::opt());
    script(&mut g, [DecisionAnswer::Discard(vec![isle, opt]), yes()]);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!(g.battlefield_find(isle).unwrap().controller, 0);
    assert!(in_graveyard(&g, 1, opt));
}

/// The Top answers its own look: the card is drawn, the Top is what lies on the library.
#[test]
fn a_top_on_top() {
    let mut g = pod(2);
    let top = ready(&mut g, 0, catalog::senseis_divining_top());
    let angel = on_top(&mut g, 0, catalog::serra_angel());
    let ability = |i| GameAction::ActivateAbility { card_id: top, ability_index: i, target: None, additional_targets: vec![], x_value: None, mode: None };
    flood(&mut g, 0);
    g.perform_action(ability(0)).unwrap();
    g.perform_action(ability(1)).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, angel) && shelved(&g, 0, top));
}

/// Convoke: a creature that came this turn pays, a red one for {R}.
#[test]
fn a_stoke_the_flames() {
    let mut g = pod(2);
    let team: Vec<_> = (0..4).map(|_| g.add_card_to_battlefield(0, catalog::raging_goblin())).collect();
    let card_id = hand(&mut g, 0, catalog::stoke_the_flames());
    let act = GameAction::CastSpellConvoke {
        card_id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
        convoke_creatures: team.clone(),
    };
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 16);
    assert!(team.iter().all(|&c| tapped(&g, c)));
}

/// Elspeth's −3 counts power as it is now, hers too.
#[test]
fn an_elspeth_sweeps_the_big() {
    let mut g = pod(2);
    let e = walker(&mut g, 0, catalog::elspeth_suns_champion(), 4);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let grown = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, grown, 2);
    let small = ready(&mut g, 1, catalog::hill_giant());
    assert!(loyalty(&mut g, e, 1, None));
    assert!(!on_board(&g, angel) && !on_board(&g, grown) && on_board(&g, small));
}

/// Elspeth Conquers Death: a planeswalker comes back with one more loyalty.
#[test]
fn an_elspeth_conquers() {
    let mut g = pod(2);
    let saga = ready(&mut g, 0, catalog::elspeth_conquers_death());
    let jace = bury(&mut g, 0, catalog::jace_beleren());
    chapter(&mut g, saga, 3);
    assert_eq!(count(&g, jace, CounterType::Loyalty), 4);
    assert!(!on_board(&g, saga));
}

/// The Scriptures' creature is an artifact for good, so chapter two passes it by.
#[test]
fn a_phyrexian_scripture() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let other = ready(&mut g, 1, catalog::serra_angel());
    let robot = ready(&mut g, 1, catalog::memnite());
    script(&mut g, [yes()]);
    let saga = cast(&mut g, catalog::phyrexian_scriptures(), &[]);
    assert_eq!((pt(&g, bears), pt(&g, other)), ((3, 3), (4, 4)));
    chapter(&mut g, saga, 2);
    assert!(on_board(&g, bears) && !on_board(&g, other) && on_board(&g, robot));
    assert!(g.computed_permanent(bears).unwrap().card_types().contains(&CardType::Artifact));
}

/// Time of Ice: what it froze thaws when the Saga goes.
#[test]
fn a_time_of_ice() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let saga = cast(&mut g, catalog::time_of_ice(), &[]);
    assert!(tapped(&g, angel));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, angel));
    destroy(&mut g, saga);
    until(&mut g, 0, TurnStep::Upkeep);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, angel));
}

/// Prince of Thralls: they pay three or lose it; a token is nobody's.
#[test]
fn a_prince_of_thralls() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::prince_of_thralls());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[1].life = 2;
    destroy(&mut g, bears);
    assert_eq!(g.battlefield_find(bears).map(|c| c.controller), Some(0));
    assert_eq!(life(&g, 1), 2);
}

/// Evil Presence: a Dryad Arbor is a Swamp, still a 1/1 creature, and no longer a Forest.
#[test]
fn an_evil_presence_on_an_arbor() {
    let mut g = pod(2);
    let arbor = ready(&mut g, 0, catalog::dryad_arbor());
    cast(&mut g, catalog::evil_presence(), &[perm(arbor)]);
    let c = g.computed_permanent(arbor).unwrap();
    assert_eq!(c.subtypes().land_types, vec![LandType::Swamp]);
    assert!(c.card_types().contains(&CardType::Creature));
    assert_eq!((c.power, c.toughness), (1, 1));
}

/// The Lord of Atlantis is everybody's: theirs grow and walk too, itself never.
#[test]
fn a_lord_of_atlantis() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::lord_of_atlantis());
    let theirs = ready(&mut g, 1, catalog::silvergill_adept());
    assert_eq!((pt(&g, lord), pt(&g, theirs)), ((2, 2), (3, 2)));
    let second = ready(&mut g, 1, catalog::lord_of_atlantis());
    assert_eq!((pt(&g, lord), pt(&g, second), pt(&g, theirs)), ((3, 3), (3, 3), (4, 3)));
}

/// Spellstutter counts Faeries as it resolves: kill one in response and the counter falls short.
#[test]
fn a_spellstutter_falls_short() {
    for shot in [false, true] {
        let mut g = pod(2);
        let clique = ready(&mut g, 0, catalog::scion_of_oona());
        g.active_player_idx = 1;
        let bears = announce(&mut g, 1, catalog::grizzly_bears(), &[]);
        announce(&mut g, 0, catalog::spellstutter_sprite(), &[]);
        while of_name(&g, "Spellstutter Sprite").is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        if shot {
            g.battlefield_find_mut(clique).unwrap().damage = 9;
            let ev = g.check_state_based_actions();
            g.dispatch_triggers_for_events(&ev);
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, bears), shot);
    }
}

/// Bitterblossom is no friend at one life.
#[test]
fn a_last_blossom() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bitterblossom());
    g.players[0].life = 1;
    upkeep(&mut g, 0);
    settle(&mut g);
    assert!(g.players[0].eliminated || g.is_game_over());
}

/// Opposition taps with what arrived this turn.
#[test]
fn an_opposition() {
    let mut g = pod(2);
    let opp = ready(&mut g, 0, catalog::opposition());
    let fresh = g.add_card_to_battlefield(0, catalog::memnite());
    let land = ready(&mut g, 1, catalog::island());
    assert!(activate(&mut g, opp, 0, &[perm(land)]));
    assert!(tapped(&g, land) && tapped(&g, fresh));
    assert!(!activate(&mut g, opp, 0, &[perm(land)]));
}

/// The Throng counts all damage to opponents this turn, whoever dealt it.
#[test]
fn a_notorious_throng() {
    let mut g = pod(3);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    cast_by(&mut g, 2, catalog::shock(), &[Target::Player(1)]);
    cast_by(&mut g, 2, catalog::shock(), &[Target::Player(0)]);
    cast(&mut g, catalog::notorious_throng(), &[]);
    assert_eq!(tokens(&g, 0).len(), 5);
}

/// One noncreature permanent for each opponent, and a Forest for each destroyed: an indestructible one is none.
#[test]
fn a_sylvan_primordial() {
    let mut g = pod(3);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let citadel = ready(&mut g, 2, catalog::darksteel_citadel());
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::forest());
    }
    enters(&mut g, 0, catalog::sylvan_primordial());
    assert!(!on_board(&g, ring) && on_board(&g, citadel));
    assert_eq!(named(&g, "Forest"), 1);
}
