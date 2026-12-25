//! `decks::alchemy_e` / `alchemy_f` — Arena's specialize, and the legends that do.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::catalog::sets::all_factories::all_catalog_card_factories;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Perpetual, Selector, Value};
use crabomination::format::{Format, validate_deck};
use crabomination::game::GameState;
use crabomination::game::types::{Target, TurnStep};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn face_of(ability: &crabomination::card::ActivatedAbility) -> Option<&str> {
    match &ability.effect {
        Effect::Specialize { into, quiet: false } => Some(into),
        _ => None,
    }
}

/// The basic whose discard pays for the `color` face.
fn basic(color: usize) -> CardDefinition {
    [catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest][color]()
}

/// Specialize `id` into its `color` face (white 0 .. green 4) from the battlefield, over `targets`.
fn specialize(g: &mut GameState, id: CardId, color: usize, targets: &[DecisionAnswer]) {
    hand(g, 0, basic(color));
    script(g, targets.iter().cloned());
    let index = {
        let d = &g.battlefield_find(id).unwrap().definition;
        d.activated_abilities.iter().enumerate().filter(|(_, a)| face_of(a).is_some()).nth(color).unwrap().0
    };
    assert!(activate(g, id, index, &[]), "color {color}");
}

fn name(g: &GameState, id: CardId) -> &'static str {
    g.find_card_anywhere(id).unwrap().definition.name
}

/// Every card that specializes reaches its five faces, each bigger or keener than the last, each a face no deck holds.
#[test]
fn every_specializer_becomes_each_of_its_faces() {
    let mut families = 0;
    for f in all_catalog_card_factories() {
        let base = f();
        let faces: Vec<String> = base.activated_abilities.iter().filter_map(face_of).map(String::from).collect();
        if faces.is_empty() {
            continue;
        }
        families += 1;
        assert!(!base.specialized && faces.len() % 5 == 0, "{}", base.name);
        for (color, into) in faces.iter().take(5).enumerate() {
            let mut g = pod(2);
            for _ in 0..6 {
                ready(&mut g, 0, catalog::wastes());
            }
            g.players[1].life = 13;
            let id = ready(&mut g, 0, base.clone());
            specialize(&mut g, id, color, &[]);
            assert_eq!(name(&g, id), into, "{}", base.name);
            let d = g.battlefield_find(id).unwrap().definition.arc();
            assert!(d.specialized && d.activated_abilities.iter().all(|a| face_of(a).is_none()), "{into}");
            let pip = Color::ALL[color];
            assert!(d.printed_colors().contains(&pip), "{into} is a {pip:?} face");
            assert!(d.power + d.toughness >= base.power + base.toughness, "{into}");
        }
    }
    assert_eq!(families, 19);
}

/// The discard is the color's own: a card of that color or a land of its type.
#[test]
fn specializing_discards_a_card_of_the_color() {
    let mut g = pod(2);
    let gale = ready(&mut g, 0, catalog::gale_conduit_of_the_arcane());
    hand(&mut g, 0, catalog::forest());
    assert!(!activate(&mut g, gale, 1, &[]), "a Forest is no blue card");
    let opt = hand(&mut g, 0, catalog::opt());
    assert!(activate(&mut g, gale, 1, &[]));
    assert!(in_graveyard(&g, 0, opt));
    assert_eq!(name(&g, gale), "Gale, Temporal Conduit");
    g.step = TurnStep::End;
    let imoen = ready(&mut g, 0, catalog::imoen_trickster_friend());
    hand(&mut g, 0, catalog::island());
    assert!(!activate(&mut g, imoen, 1, &[]), "only as a sorcery");
}

/// What had changed the card perpetually, and what it had gained, stay with the face.
#[test]
fn a_face_keeps_perpetual_changes_and_gained_abilities() {
    let mut g = pod(2);
    let gale = ready(&mut g, 0, catalog::gale_conduit_of_the_arcane());
    let change = Perpetual {
        pump: Some((Value::Const(2), Value::Const(1))),
        keywords: vec![Keyword::Trample],
        ..Default::default()
    };
    resolve(&mut g, &Effect::Perpetually { what: Selector::This, change: Box::new(change) }, gale, 0);
    specialize(&mut g, gale, 2, &[]);
    assert_eq!(pt(&g, gale), (6, 6));
    assert!(has(&g, gale, Keyword::Trample));
    // The changes follow it off the battlefield, and so does the face.
    resolve(&mut g, &Effect::Move { what: Selector::This, to: hand_of_owner() }, gale, 0);
    let d = &g.players[0].hand.iter().find(|c| c.id == gale).unwrap().definition;
    assert_eq!((d.name, d.power, d.copiable().power), ("Gale, Abyssal Conduit", 6, 4));

    // Lae'zel's gained escape act outlives the specializing, not the permanent.
    let laezel = cast(&mut g, catalog::laezel_githyanki_warrior(), &[]);
    let gained = |g: &GameState| g.find_card_anywhere(laezel).unwrap().definition.triggered_abilities.len();
    assert_eq!(gained(&g), 2);
    specialize(&mut g, laezel, 3, &[]);
    assert_eq!(gained(&g), 3);
    assert_eq!(tokens(&g, 0).len(), 2);
    resolve(&mut g, &Effect::Move { what: Selector::This, to: hand_of_owner() }, laezel, 0);
    assert_eq!(gained(&g), 2);
}

fn hand_of_owner() -> crabomination::effect::ZoneDest {
    crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::You)
}

/// A face is no card for a deck, whatever the format.
#[test]
fn a_specialized_face_is_in_no_deck() {
    let mut deck = vec![catalog::island(); 59];
    deck.push(catalog::gale_temporal_conduit());
    assert!(validate_deck(&deck, Format::Freeform).is_err());
}

/// Karlach specializes from the graveyard, and comes back perpetually unable to block.
#[test]
fn karlach_specializes_from_the_graveyard() {
    let mut g = pod(2);
    let karlach = bury(&mut g, 0, catalog::karlach_raging_tiefling());
    hand(&mut g, 0, catalog::plains());
    assert!(activate(&mut g, karlach, 5, &[]));
    assert!(on_board(&g, karlach));
    assert_eq!(name(&g, karlach), "Karlach, Tiefling Zealot");
    assert!(has(&g, karlach, Keyword::CantBlock));
    assert_eq!(tokens(&g, 0).len(), 1, "from any zone: a Knight");
    // From the battlefield she never left.
    let other = ready(&mut g, 1, catalog::grizzly_bears());
    let mut h = pod(2);
    let karlach = ready(&mut h, 0, catalog::karlach_raging_tiefling());
    let foe = ready(&mut h, 1, catalog::grizzly_bears());
    specialize(&mut h, karlach, 3, &[DecisionAnswer::Target(perm(foe))]);
    assert!(!has(&h, karlach, Keyword::CantBlock) && has(&h, foe, Keyword::CantBlock));
    assert!(on_board(&g, other));
}

/// Karlach, Tiefling Spellrager's find is free this turn.
#[test]
fn spellrager_casts_what_she_seeks() {
    let mut g = pod(2);
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    let karlach = ready(&mut g, 0, catalog::karlach_raging_tiefling());
    specialize(&mut g, karlach, 1, &[]);
    assert!(in_hand(&g, 0, bolt));
    g.players[0].mana_pool.empty();
    g.perform_action(crabomination::game::GameAction::CastFromZoneWithoutPaying {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    crabomination::game::drain_stack(&mut g);
    assert_eq!(life(&g, 1), 17);
}

/// Lukamina's form dies back into the druid, tapped.
#[test]
fn lukamina_unspecializes_as_she_dies() {
    let mut g = pod(2);
    for _ in 0..5 {
        ready(&mut g, 0, catalog::forest());
    }
    let lukamina = ready(&mut g, 0, catalog::lukamina_moon_druid());
    hand(&mut g, 0, catalog::mountain());
    assert!(!activate(&mut g, lukamina, 3, &[]), "five lands");
    ready(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, lukamina, 3, &[]));
    assert_eq!((name(&g, lukamina), tokens(&g, 0).len()), ("Lukamina, Wolf Form", 1));
    destroy(&mut g, lukamina);
    assert!(on_board(&g, lukamina) && tapped(&g, lukamina));
    assert_eq!(name(&g, lukamina), "Lukamina, Moon Druid");
    destroy(&mut g, lukamina);
    assert!(in_graveyard(&g, 0, lukamina));
}

/// Gut's faces copy the creature card her fight exiled.
#[test]
fn gut_copies_what_she_killed() {
    let mut g = pod(2);
    let ox = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear)), DecisionAnswer::Target(perm(ox))]);
    let gut = enters(&mut g, 0, catalog::gut_fanatical_priestess());
    assert!(exiled(&g, bear), "exiled instead of dying");
    specialize(&mut g, gut, 2, &[]);
    let copy = *tokens(&g, 0).last().expect("a copy of the Bears");
    assert_eq!((name(&g, copy), pt(&g, copy)), ("Grizzly Bears", (4, 4)));
    assert!(has(&g, copy, Keyword::Menace) && has(&g, copy, Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!on_board(&g, copy));
}

/// Imoen specializes cheaper with a graveyard, and trades spells in it for each hit.
#[test]
fn imoen_spends_her_graveyard() {
    let mut g = pod(2);
    let imoen = ready(&mut g, 0, catalog::imoen_trickster_friend());
    bury(&mut g, 0, catalog::opt());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    hand(&mut g, 0, catalog::plains());
    hand(&mut g, 0, catalog::mountain());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: imoen,
        ability_index: 3,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    crabomination::game::drain_stack(&mut g);
    assert_eq!(name(&g, imoen), "Imoen, Chaotic Trickster");
    script(&mut g, [DecisionAnswer::Cards(vec![bolt])]);
    assert!(attack(&mut g, imoen, 1));
    combat(&mut g);
    assert!(exiled(&g, bolt));
    assert_eq!(life(&g, 1), 20 - 3 - 2);
}

/// Alora's attacker slips through and comes home, and the face is paid for it.
#[test]
fn alora_brings_the_attacker_home() {
    let mut g = pod(2);
    let alora = ready(&mut g, 0, catalog::alora_cheerful_assassin());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(attack_all(&mut g, &[(bear, 1)]));
    assert!(has(&g, bear, Keyword::Unblockable));
    combat(&mut g);
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, bear) && on_board(&g, alora));
    assert_eq!(life(&g, 1), 20 - 2 - 2);
}

/// Ambergris swaps the hand for two cards; her faces count what went.
#[test]
fn ambergris_counts_the_discards() {
    let mut g = pod(2);
    let ambergris = ready(&mut g, 0, catalog::ambergris_agent_of_destruction());
    for _ in 0..3 {
        hand(&mut g, 0, catalog::opt());
    }
    script(&mut g, [yes()]);
    assert!(attack(&mut g, ambergris, 1));
    assert_eq!((cards(&g, 0), life(&g, 1)), (2, 17));
}

/// Vhal turns study counters into the size of the payoff.
#[test]
fn vhal_studies_for_the_exam() {
    let mut g = pod(2);
    let vhal = ready(&mut g, 0, catalog::vhal_eager_scholar());
    let foe = ready(&mut g, 1, catalog::colossal_dreadmaw());
    resolve(
        &mut g,
        &Effect::AddCounter { what: Selector::This, kind: CounterType::Study, amount: Value::Const(6) },
        vhal,
        0,
    );
    specialize(&mut g, vhal, 3, &[]);
    assert_eq!(count(&g, vhal, CounterType::Study), 0);
    assert!(in_graveyard(&g, 1, foe), "6 damage to the 6/6");
}

/// Viconia's faces conjure prismatic duplicates of what she robbed from graves.
#[test]
fn viconia_brings_back_a_duplicate() {
    let mut g = pod(2);
    let viconia = ready(&mut g, 0, catalog::viconia_nightsingers_disciple());
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, viconia, 0, &[perm(bear)]));
    assert!(exiled(&g, bear));
    specialize(&mut g, viconia, 4, &[]);
    let dup = g.players[0].hand.iter().find(|c| c.definition.name == "Grizzly Bears").expect("a duplicate").id;
    // Prismatic: green pips off any mana.
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(crabomination::game::GameAction::CastSpell {
        card_id: dup,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    crabomination::game::drain_stack(&mut g);
    assert_eq!(pt(&g, dup), (4, 4));
}

/// Wilson teaches from the graveyard, for good.
#[test]
fn wilson_teaches_from_the_grave() {
    let mut g = pod(2);
    let wilson = bury(&mut g, 0, catalog::wilson_majestic_bear());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, wilson, 0, &[perm(bear)]));
    assert!(exiled(&g, wilson));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(has(&g, bear, Keyword::Trample));
}

/// Jaheira's hexproof is from artifact and enchantment sources only.
#[test]
fn jaheira_is_hexproof_from_two_card_types() {
    let mut g = pod(2);
    let jaheira = ready(&mut g, 0, catalog::jaheira_harper_emissary());
    let ward = Keyword::HexproofFromCardTypes(vec![CardType::Artifact, CardType::Enchantment]);
    assert!(has(&g, jaheira, ward));
    let mut h = pod(2);
    let theirs = ready(&mut h, 1, catalog::jaheira_harper_emissary());
    assert!(!legal(&h, catalog::pacifism(), &[perm(theirs)]), "an Aura spell is an enchantment");
    assert!(legal(&h, catalog::murder(), &[perm(theirs)]));
    let rock = ready(&mut g, 1, catalog::sol_ring());
    specialize(&mut g, jaheira, 4, &[DecisionAnswer::Target(perm(rock))]);
    assert!(in_graveyard(&g, 1, rock));
    assert_eq!(life(&g, 0), 24);
}

/// Wyll takes a prize, then spends it on the Blade Pact.
#[test]
fn wyll_sacrifices_for_his_pact() {
    let mut g = pod(2);
    let rock = ready(&mut g, 1, catalog::sol_ring());
    let wyll = enters(&mut g, 0, catalog::wyll_pact_bound_duelist());
    assert_eq!(g.battlefield_find(rock).unwrap().controller, 0);
    specialize(&mut g, wyll, 4, &[yes(), DecisionAnswer::Cards(vec![rock])]);
    assert!(in_graveyard(&g, 1, rock));
    assert_eq!(pt(&g, wyll), (8, 8));
}

/// Shadowheart specializes once anyone is low, and bleeds for profit on your turn only.
#[test]
fn shadowheart_profits_from_loss() {
    let mut g = pod(2);
    let heart = ready(&mut g, 0, catalog::shadowheart_sharran_cleric());
    hand(&mut g, 0, catalog::island());
    assert!(!activate(&mut g, heart, 1, &[]), "nobody is at 13");
    g.players[1].life = 13;
    assert!(activate(&mut g, heart, 1, &[]));
    let before = cards(&g, 0);
    end_step(&mut g, 0);
    assert_eq!((life(&g, 0), life(&g, 1), cards(&g, 0)), (19, 12, before + 1));
}

/// Rasaad's captive is humbled for good, and Lulu's fliers pay by the head.
#[test]
fn rasaad_and_lulu() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let rasaad = enters(&mut g, 0, catalog::rasaad_monk_of_selune());
    assert!(exiled(&g, angel));
    specialize(&mut g, rasaad, 0, &[]);
    destroy(&mut g, rasaad);
    assert_eq!(pt(&g, angel), (1, 1));
    assert!(!has(&g, angel, Keyword::Flying));

    let lulu = ready(&mut g, 0, catalog::lulu_vengeful_hollyphant());
    let flock = [ready(&mut g, 0, catalog::serra_angel()), ready(&mut g, 0, catalog::serra_angel())];
    assert!(attack_all(&mut g, &[(lulu, 1), (flock[0], 1), (flock[1], 1)]));
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

/// Skanos lends its keyword and power; Sarevok its graveyard.
#[test]
fn skanos_and_sarevok_lend_power() {
    let mut g = pod(2);
    let skanos = ready(&mut g, 0, catalog::skanos_red_dragon_vassal());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(skanos, 1), (bear, 1)]));
    assert_eq!(pt(&g, bear), (7, 2));
    assert!(has(&g, bear, Keyword::FirstStrike));

    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    let sarevok = ready(&mut g, 0, catalog::sarevok_the_usurper());
    specialize(&mut g, sarevok, 2, &[]);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Grizzly Bears").count(), 3);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, sarevok), (7, 4));
}

/// Klement's three finds leave one card, and Temper gives back what it takes.
#[test]
fn klement_studies_and_storms() {
    let mut g = pod(2);
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    let klement = ready(&mut g, 0, catalog::klement_novice_acolyte());
    specialize(&mut g, klement, 1, &[]);
    assert_eq!(cards(&g, 0), 1);

    let storm = ready(&mut g, 0, catalog::klement_tempest_acolyte());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    resolve(&mut g, &Effect::DealDamage { to: Selector::This, amount: Value::Const(2) }, storm, 0);
    assert_eq!(life(&g, 1), 18);
}

/// The bot specializes with a spare land, on the battlefield and from the graveyard.
#[test]
fn the_bot_specializes() {
    use crabomination::game::GameAction;
    use crabomination::server::bot::{Bot, HeuristicBot};
    for buried in [false, true] {
        let mut g = pod(2);
        g.players[0].lands_played_this_turn = 1;
        for _ in 0..7 {
            ready(&mut g, 0, catalog::forest());
        }
        let def = catalog::karlach_raging_tiefling();
        let karlach = if buried { bury(&mut g, 0, def) } else { ready(&mut g, 0, def) };
        hand(&mut g, 0, catalog::forest());
        let mut bot = HeuristicBot::new();
        for _ in 0..12 {
            let Some(action) = bot.next_action(&g, 0) else { break };
            if matches!(action, GameAction::PassPriority) || g.perform_action(action).is_err() {
                break;
            }
            crabomination::game::drain_stack(&mut g);
        }
        assert_eq!(name(&g, karlach), "Karlach, Tiefling Guardian", "buried: {buried}");
    }
}
