//! `decks::alchemy_h` — seek, conjure, boons, spellbooks and perpetual change, A to M.

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword, LandType, Supertype};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

fn buried(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].graveyard.iter().map(|c| c.definition.name).collect()
}

fn play(g: &mut GameState, id: CardId, target: Option<Target>) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastSpell {
            card_id: id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn bounce(g: &mut GameState, id: CardId) {
    let home = Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOf(Selector::This.into())) };
    resolve(g, &home, id, 0);
}

/// The hand attacks: one nonland card exiled, and what its owner gets for it.
#[test]
fn hand_attacks_take_one_card_and_pay_for_it() {
    let mut g = pod(2);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    hand(&mut g, 1, catalog::island());
    cast(&mut g, catalog::bend_mortal_limits(), &[Target::Player(1)]);
    assert!(exiled(&g, bear) && buried(&g, 0).contains(&"Grizzly Bears"));

    let mut g = pod(2);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    enters(&mut g, 0, catalog::boisterous_clique());
    assert!(exiled(&g, bear) && held(&g, 1) == ["Mind Stone"]);

    let mut g = pod(2);
    hand(&mut g, 1, catalog::llanowar_elves());
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::break_expectations(), &[Target::Player(1)]);
    assert!(exiled(&g, bear) && held(&g, 1).len() == 2, "{:?}", held(&g, 1));
}

/// Cackling Observer's victim finds a cheaper card once it's gone.
#[test]
fn observer_repays_with_a_cheaper_card() {
    let mut g = pod(2);
    let ox = hand(&mut g, 1, catalog::colossal_dreadmaw());
    on_top(&mut g, 1, catalog::grizzly_bears());
    let imp = enters(&mut g, 0, catalog::cackling_observer());
    assert!(exiled(&g, ox));
    destroy(&mut g, imp);
    assert_eq!(held(&g, 1), ["Grizzly Bears"]);
}

/// Boons: counters, keywords and fights on the next spell that fits, once.
#[test]
fn boons_ride_the_next_spell() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::champions_of_tyr());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    let first = cast(&mut g, catalog::grizzly_bears(), &[]);
    let second = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(has(&g, first, Keyword::Flying) && pt(&g, first) == (2, 2), "the flying counter was picked");
    assert_eq!((pt(&g, second), has(&g, second, Keyword::Flying)), ((2, 2), false));

    // Dragonborn Immolator notes the power it died with.
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::dragonborn_immolator());
    assert!(activate(&mut g, dragon, 0, &[]));
    destroy(&mut g, dragon);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, bear), (6, 2));
    bounce(&mut g, bear);
    assert_eq!(g.players[0].hand[0].definition.power, 6, "perpetually");
}

/// The excess of 4 damage is noted, and spent on the next spell.
#[test]
fn excess_damage_is_noted() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::mephits_enthusiasm(), &[perm(bear)]);
    let mine = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, mine), (4, 2));

    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::molten_impact(), &[perm(elf)]);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(g.battlefield_find(ox).unwrap().damage, 3);
}

/// Seekers read the card they paid with.
#[test]
fn seekers_seek_by_what_they_paid() {
    let mut g = pod(2);
    let chaff = hand(&mut g, 0, catalog::grizzly_bears());
    let ox = on_top(&mut g, 0, catalog::colossal_dreadmaw());
    on_top(&mut g, 0, catalog::llanowar_elves());
    ready(&mut g, 0, catalog::ghitu_embercoiler());
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert!(in_graveyard(&g, 0, chaff) && exiled(&g, ox), "only the Dreadmaw costs more");

    let mut g = pod(2);
    let rock = bury(&mut g, 0, catalog::sol_ring());
    on_top(&mut g, 0, catalog::mind_stone());
    ready(&mut g, 0, catalog::cogwork_progenitor());
    script(&mut g, [DecisionAnswer::Cards(vec![rock])]);
    end_step(&mut g, 0);
    let gnome = g.players[0].hand.iter().find(|c| c.definition.name == "Mind Stone").unwrap();
    assert!(exiled(&g, rock) && gnome.definition.is_creature());
    assert_eq!((gnome.definition.power, gnome.definition.toughness), (1, 1));
    assert!(gnome.definition.subtypes.creature_types.contains(&CreatureType::Gnome));
}

/// Vivid: X cards, each X cheaper, X the colors among your permanents.
#[test]
fn circadian_struggle_is_vivid() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::serra_angel());
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::colossal_dreadmaw());
    }
    cast(&mut g, catalog::circadian_struggle(), &[]);
    assert_eq!(held(&g, 0), ["Colossal Dreadmaw"; 2]);
    let ox = g.players[0].hand[0].id;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Green, 4);
    assert!(play(&mut g, ox, None), "{{4}}{{G}}{{G}} less {{2}}");
}

/// Prepared by its own trigger, a creature's other spell is castable.
#[test]
fn triggers_prepare_their_creature() {
    let mut g = pod(2);
    let conductor = ready(&mut g, 0, catalog::crescendo_conductor());
    ready(&mut g, 0, catalog::great_fang_chroniclers());
    let ape = g.battlefield.last().unwrap().id;
    assert!(activate(&mut g, ape, 0, &[]) && !activate(&mut g, ape, 0, &[]), "only once");
    assert_eq!(named(&g, "Muraganda Petroglyphs"), 1);
    assert_eq!(count(&g, conductor, CounterType::Prepared), 1);
    let crow = ready(&mut g, 0, catalog::galathul_galecaller());
    assert!(attack(&mut g, crow, 1));
    assert_eq!(count(&g, crow, CounterType::Prepared), 1);
}

/// The Hourglass Coven drafts two Hags, and they do their work.
#[test]
fn the_coven_gathers() {
    let mut g = pod(3);
    let coven = enters(&mut g, 0, catalog::the_hourglass_coven());
    let hags: Vec<CardId> = g.battlefield.iter().filter(|c| c.id != coven).map(|c| c.id).collect();
    assert_eq!(hags.len(), 2);
    assert!(hags.iter().all(|&h| pt(&g, h) == (3, 3)));

    let mut g = pod(3);
    ready(&mut g, 0, catalog::hag_of_syphoned_breath());
    ready(&mut g, 0, catalog::hag_of_scoured_thoughts());
    let duress = ready(&mut g, 0, catalog::hag_of_dark_duress());
    ready(&mut g, 0, catalog::hag_of_mages_doom());
    ready(&mut g, 0, catalog::hag_of_noxious_nightmares());
    ready(&mut g, 0, catalog::hag_of_deaths_legion());
    let spared = hand(&mut g, 1, catalog::opt());
    upkeep(&mut g, 0);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [22, 18, 18]);
    assert!(!in_hand(&g, 1, spared) && g.players[1].library.len() == 5 && g.players[2].graveyard.is_empty());
    assert!(has(&g, duress, Keyword::Menace) && tokens(&g, 0).len() == 1);
}

/// Hag of Ceaseless Torment takes 3 from whoever pays nothing.
#[test]
fn torment_is_paid_or_suffered() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hag_of_ceaseless_torment());
    ready(&mut g, 0, catalog::hag_of_twisted_visions());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 1), 17);
}

/// Housemeld's captive comes back yours, and only an enchantment.
#[test]
fn housemeld_furnishes_the_house() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::housemeld(), &[perm(angel)]);
    assert!(exiled(&g, angel));
    end_step(&mut g, 0);
    let chair = g.battlefield_find(angel).unwrap();
    assert_eq!((chair.controller, chair.definition.card_types.clone()), (0, vec![CardType::Enchantment]));
    assert!(chair.definition.subtypes.creature_types.is_empty());
}

/// A land in the library turns Island, basic, and draws as it enters.
#[test]
fn hydroponics_waters_a_library_land() {
    let mut g = pod(2);
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::wastes());
    let bug = ready(&mut g, 0, catalog::hydroponics_architect());
    assert!(attack(&mut g, bug, 1));
    let land = g.players[0].library[0].definition.arc();
    assert!(land.subtypes.land_types.contains(&LandType::Island) && land.supertypes.contains(&Supertype::Basic));
    assert_eq!(land.triggered_abilities.len(), 1);
}

/// Kavaron Consumed's arrival is a 4/4 for a turn, and stays one in the graveyard.
#[test]
fn kavaron_consumes_a_rock() {
    let mut g = pod(2);
    let rock = hand(&mut g, 0, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Cards(vec![rock])]);
    cast(&mut g, catalog::kavaron_consumed(), &[]);
    assert_eq!(pt(&g, rock), (4, 4));
    assert!(has(&g, rock, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, rock));
    assert!(g.players[0].graveyard.iter().find(|c| c.id == rock).unwrap().definition.is_creature());
}

/// Legion Reconsecrator raises a skeleton in kind, and its own death a frail creature.
#[test]
fn legion_reconsecrator_raises_the_frail() {
    let mut g = pod(2);
    let vampire = ready(&mut g, 0, catalog::legion_reconsecrator());
    let angel = bury(&mut g, 1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    assert!(attack(&mut g, vampire, 1));
    assert!(exiled(&g, angel));
    let bones = g.players[0].graveyard.iter().find(|c| c.definition.name == "Serra Angel").unwrap();
    let (id, d) = (bones.id, bones.definition.arc());
    assert_eq!((d.power, d.toughness), (3, 1));
    assert_eq!(d.printed_colors().len(), 2);
    destroy(&mut g, vampire);
    assert!(on_board(&g, id));
}

/// Mephidross Slime splits into two, each twice the size.
#[test]
fn mephidross_slime_doubles() {
    let mut g = pod(2);
    let slime = ready(&mut g, 0, catalog::mephidross_slime());
    destroy(&mut g, slime);
    let sizes: Vec<i32> = g.players[0]
        .library
        .iter()
        .filter(|c| c.definition.name == "Mephidross Slime")
        .map(|c| c.definition.power + c.definition.toughness)
        .collect();
    assert_eq!(sizes, [12, 12]);
}

/// Minthara intensifies once a turn, wherever her copies are.
#[test]
fn minthara_intensifies_once_a_turn() {
    let mut g = pod(2);
    let minthara = ready(&mut g, 0, catalog::minthara_of_the_absolute());
    let spare = hand(&mut g, 0, catalog::minthara_of_the_absolute());
    let fodder = [ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::sol_ring())];
    for f in fodder {
        destroy(&mut g, f);
    }
    assert_eq!(pt(&g, minthara), (3, 4));
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == spare).unwrap().definition.intensity, 1);
}

/// Mothrider Cavalry is {2} cheaper beside its own kind alone.
#[test]
fn mothriders_ride_together() {
    let mut g = pod(2);
    let moth = hand(&mut g, 0, catalog::mothrider_cavalry());
    hand(&mut g, 0, catalog::mothrider_cavalry());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::White, 2);
    assert!(!play(&mut g, moth, None));
    resolve(&mut g, &Effect::Exile { what: Selector::ExactObjects(vec![bear]) }, moth, 0);
    assert!(play(&mut g, moth, None));
}

/// Great Desert Hellion eats a card a turn, or dies.
#[test]
fn the_hellion_must_be_fed() {
    let mut g = pod(2);
    let hellion = ready(&mut g, 0, catalog::great_desert_hellion());
    hand(&mut g, 0, catalog::opt());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, hellion) && g.battlefield_find(hellion).unwrap().definition.intensity == 2);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(in_graveyard(&g, 0, hellion));
    assert_eq!(cards(&g, 0), 2, "its intensity, last known");
}

/// Pigs, Hags and Geese: the spellbooks onto the battlefield.
#[test]
fn swine_rebel() {
    let mut g = pod(2);
    cast(&mut g, catalog::swine_rebellion(), &[]);
    assert_eq!((g.battlefield.len(), cards(&g, 0)), (1, 1), "two of your choice, one enters");
    let mut g = pod(2);
    for f in [catalog::first_little_pig, catalog::second_little_pig, catalog::third_little_pig] {
        ready(&mut g, 0, f());
    }
    cast(&mut g, catalog::swine_rebellion(), &[]);
    assert_eq!(["First Little Pig", "Second Little Pig", "Third Little Pig"].map(|p| named(&g, p)), [2, 2, 2]);
}

/// A duplicate of each nontoken artifact destroyed, castable for {R}.
#[test]
fn flames_reforge_what_they_melt() {
    let mut g = pod(2);
    let rock = ready(&mut g, 1, catalog::sol_ring());
    let stone = ready(&mut g, 1, catalog::mind_stone());
    cast(&mut g, catalog::flames_of_moradin(), &[perm(rock), perm(stone)]);
    let mut hand = held(&g, 0);
    hand.sort();
    assert_eq!(hand, ["Mind Stone", "Sol Ring"]);
    assert!(g.players[0].hand.iter().all(|c| c.definition.alternative_cost.is_some()));
}

/// Fragment Reality swaps a permanent for a cheaper random creature, for its controller.
#[test]
fn fragment_reality_leaves_a_lesser_creature() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    on_top(&mut g, 1, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::fragment_reality(), &[perm(angel)]);
    assert!(exiled(&g, angel) && tapped(&g, bear));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// Echoing Cavern seeks the type it chose, once.
#[test]
fn echoing_cavern_seeks_its_type() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::llanowar_elves());
    on_top(&mut g, 0, catalog::grizzly_bears());
    let cave = ready(&mut g, 0, catalog::echoing_cavern());
    g.battlefield_find_mut(cave).unwrap().chosen_creature_type = Some(CreatureType::Elf);
    assert!(activate(&mut g, cave, 2, &[]));
    assert_eq!(held(&g, 0), ["Llanowar Elves"]);
}

/// Double team, granted for good, to the board and to each spell.
#[test]
fn the_legion_swears_in_every_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::sworn_to_the_legion());
    assert!(attack(&mut g, bear, 1));
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);
    assert!(g.players[0].hand[0].definition.triggered_abilities.is_empty(), "both lose it");
    begin(&mut g, 0, TurnStep::PreCombatMain);
    let elf = cast(&mut g, catalog::llanowar_elves(), &[]);
    assert_eq!(g.battlefield_find(elf).unwrap().definition.triggered_abilities.len(), 1);
}

/// Affinity for Goats, and a new one each turn.
#[test]
fn goats_make_spells_cheaper() {
    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::the_grand_goatnapper());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, boss, 0, &[perm(bear)]));
    assert!(g.battlefield_find(bear).unwrap().definition.subtypes.creature_types.contains(&CreatureType::Goat));
    assert_eq!(held(&g, 0), ["Goatnap"]);
    let next = hand(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Green, 1);
    assert!(play(&mut g, next, None));
}

/// The kicked Mist Moon teaches a card in hand its trick.
#[test]
fn the_mist_moon_teaches() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let moon = hand(&mut g, 0, catalog::pull_of_the_mist_moon());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: moon,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, angel));
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(play(&mut g, bear, None));
    assert!(exiled(&g, elf));
    destroy(&mut g, moon);
    assert!(on_board(&g, angel) && exiled(&g, elf));
}

/// Circadian aside, the rest: a spell each, in one line of state.
#[test]
fn small_change() {
    // Blood Age Muster: once a turn, a 2/2 from its book.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_age_muster());
    let dead = bury(&mut g, 0, catalog::opt());
    bounce(&mut g, dead);
    assert_eq!(g.battlefield.len(), 2);
    let fresh = g.battlefield.last().unwrap().definition.arc();
    assert_eq!((fresh.power, fresh.toughness), (2, 2));

    // Algorithmic Ferocity counts dear cards; Intruder's Inquisition the excess.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::serra_angel());
    hand(&mut g, 0, catalog::colossal_dreadmaw());
    hand(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::algorithmic_ferocity(), &[perm(bear), perm(foe)]);
    assert!(in_graveyard(&g, 1, foe) && on_board(&g, bear));
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let ox = hand(&mut g, 1, catalog::colossal_dreadmaw());
    hand(&mut g, 1, catalog::opt());
    cast(&mut g, catalog::intruders_inquisition(), &[perm(bear), perm(elf)]);
    assert!(in_graveyard(&g, 1, ox) && cards(&g, 1) == 1);

    // Citystalker Connoisseur: the dearest nonland card.
    let mut g = pod(2);
    let ox = hand(&mut g, 1, catalog::colossal_dreadmaw());
    hand(&mut g, 1, catalog::opt());
    enters(&mut g, 0, catalog::citystalker_connoisseur());
    assert!(in_graveyard(&g, 1, ox) && tokens(&g, 0).len() == 1);

    // Jon Irenicus: more library than they have, a card; else they mill.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::jon_irenicus_the_exile());
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 0), g.players[1].library.len()), (0, 5));
    end_step(&mut g, 0);
    assert_eq!(cards(&g, 0), 1);

    // Kami of Transmutation, Riveteers Provocateur, Aquatic Subtlety: cards in hand change.
    let mut g = pod(2);
    hand(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::kami_of_transmutation());
    assert_eq!(g.players[0].hand[0].definition.card_types.len(), 2);
    enters(&mut g, 0, catalog::riveteers_provocateur());
    assert!(g.players[0].hand[0].definition.alternative_cost.as_ref().unwrap().blitz);

    // Mangled Soulrager switches the board, then each arrival.
    let mut g = pod(2);
    let ox = ready(&mut g, 1, catalog::llanowar_elves());
    let rager = enters(&mut g, 0, catalog::mangled_soulrager());
    assert_eq!((pt(&g, rager), pt(&g, ox)), ((4, 1), (1, 1)));
    let lions = cast(&mut g, catalog::savannah_lions(), &[]);
    assert_eq!(pt(&g, lions), (1, 2));
}
