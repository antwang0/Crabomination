//! The two-hundred-thirty-eighth run: the duel pools' cards read against
//! their own rulings. Card rows are `commander_texts.rs`, the rest engine.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardDefinition, CounterType, Keyword, SelectionRequirement as R, Zone};
use crabomination::catalog::{self, commander_text};
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::*;

fn printed(d: CardDefinition) -> CardDefinition {
    commander_text(&d).unwrap_or_else(|| panic!("{} has no row", d.name))
}

fn cast(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>, more: Vec<Target>, mode: Option<usize>, x: Option<u32>) -> bool {
    let card_id = g.add_card_to_hand(p, def);
    go(g, p, GameAction::CastSpell { card_id, target, additional_targets: more, mode, x_value: x })
}

fn does(g: &mut GameState, p: usize, effect: Effect, target: Option<Target>) {
    let e = g.resolve_effect(&effect, &EffectContext::for_spell(p, target, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&e);
    g.check_state_based_actions();
}

fn slain(g: &mut GameState, id: CardId) {
    does(g, 0, Effect::Destroy { what: Selector::Target(0) }, perm(id));
    drain_stack(g);
}

fn named(g: &GameState, p: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == name).map(|c| c.id).collect()
}

/// Any permanent is a legal target; only a blue one goes (2016-06-08 ruling).
#[test]
fn a_blast_targets_anything() {
    let mut g = game(2);
    let (green, blue) = (g.add_card_to_battlefield(1, catalog::grizzly_bears()), g.add_card_to_battlefield(1, catalog::air_elemental()));
    assert!(cast(&mut g, 0, printed(catalog::pyroblast()), perm(green), vec![], Some(1), None));
    assert!(cast(&mut g, 0, printed(catalog::pyroblast()), perm(blue), vec![], Some(1), None));
    assert_eq!((on_board(&g, green), on_board(&g, blue)), (true, false));
}

/// "Untap up to three lands": whoever's they are.
#[test]
fn frantic_search_reads_any_land() {
    let d = catalog::frantic_search();
    assert!(!format!("{:?}", d.effect).contains("ControlledByYou"));
    let d = printed(catalog::teferi_hero_of_dominaria());
    assert!(!format!("{:?}", d.loyalty_abilities[0].effect).contains("ControlledByYou"));
}

/// Eternalize—{2}{W}{W}, Discard a card.
#[test]
fn sunscourge_champion_wants_a_card() {
    let mut g = game(2);
    let id = g.add_card_to_graveyard(0, printed(catalog::sunscourge_champion()));
    assert!(!go(&mut g, 0, ability(id, 0, None)));
    let paid = g.add_card_to_hand(0, catalog::forest());
    assert!(go(&mut g, 0, ability(id, 0, None)));
    assert!(buried(&g, 0, paid));
    assert_eq!(named(&g, 0, "Sunscourge Champion").len(), 1);
}

/// It copies a spell you control, not theirs.
#[test]
fn choreographed_sparks_is_for_your_own() {
    let mut g = game(2);
    let bolt = put_on_stack(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    let id = g.add_card_to_hand(0, printed(catalog::choreographed_sparks()));
    fund(&mut g, 0);
    let copy = GameAction::CastSpellSpree { card_id: id, spree_modes: vec![0], target: perm(bolt), additional_targets: vec![], x_value: None };
    assert!(!act(&mut g, 0, copy));
}

/// Its trigger exiles the card first, and drains only for that.
#[test]
fn creeping_chill_gone_from_the_graveyard() {
    for gone in [false, true] {
        let mut g = game(2);
        let id = g.next_id();
        g.players[0].add_to_library_top(id, printed(catalog::creeping_chill()));
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        does(&mut g, 0, Effect::Mill { who: Selector::You, amount: Value::ONE }, None);
        assert_eq!(g.stack.len(), 1);
        if gone {
            let i = g.players[0].graveyard.iter().position(|c| c.id == id).unwrap();
            let c = g.players[0].graveyard.remove(i);
            g.players[0].hand.push(c);
        }
        drain_stack(&mut g);
        assert_eq!((g.players[1].life, exiled(&g, id)), if gone { (20, false) } else { (17, true) });
    }
}

/// The land asks as the ability resolves; it can be activated any time.
#[test]
fn a_hideaway_land_asks_on_resolution() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, printed(catalog::spinerock_knoll()));
    g.clear_sickness(id);
    assert!(go(&mut g, 0, ability(id, 1, None)));
}

/// With two cards: one to hand, one to the bottom, none to exile.
#[test]
fn expressive_iteration_with_two_cards() {
    let mut g = game(2);
    g.players[0].library.truncate(2);
    assert!(cast(&mut g, 0, printed(catalog::expressive_iteration()), None, vec![], None, None));
    assert_eq!((g.players[0].hand.len(), g.players[0].library.len(), g.exile.len()), (1, 1, 0));
    let mut g = game(2);
    assert!(cast(&mut g, 0, printed(catalog::expressive_iteration()), None, vec![], None, None));
    assert_eq!((g.players[0].hand.len(), g.exile.len()), (1, 1));
}

/// Six lands, itself among them as a creature: +2/+2 once.
#[test]
fn sylvan_advocate_as_a_land() {
    let mut g = game(2);
    for _ in 0..6 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let id = g.add_card_to_battlefield(0, printed(catalog::sylvan_advocate()));
    assert_eq!(pt(&g, id), (4, 5));
    g.add_card_to_battlefield(0, catalog::ashaya_soul_of_the_wild());
    assert_eq!(pt(&g, id), (4, 5));
}

/// Two other lands: tapped. Two activations: two Goblins an attack.
#[test]
fn den_of_the_bugbear() {
    let mut g = game(2);
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    let id = g.add_card_to_hand(0, printed(catalog::den_of_the_bugbear()));
    assert!(go(&mut g, 0, GameAction::PlayLand(id)));
    assert!(g.battlefield_find(id).unwrap().tapped);
    g.battlefield_find_mut(id).unwrap().tapped = false;
    for _ in 0..2 {
        assert!(go(&mut g, 0, ability(id, 1, None)));
    }
    attack(&mut g, &[id], 1);
    drain_stack(&mut g);
    assert_eq!(named(&g, 0, "Goblin").len(), 2);
}

/// Exiled from the battlefield, not from a graveyard.
#[test]
fn soulherder_counts_the_battlefield() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, printed(catalog::soulherder()));
    let dead = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let live = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    does(&mut g, 0, Effect::Exile { what: Selector::ExactObjects(vec![dead]) }, None);
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (1, 1));
    does(&mut g, 0, Effect::Exile { what: Selector::Target(0) }, perm(live));
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (2, 2));
}

/// A copy loses "{T}: Add {C}" and keeps the copying.
#[test]
fn thespians_stage_keeps_one_ability() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, printed(catalog::thespians_stage()));
    let isle = g.add_card_to_battlefield(1, catalog::island());
    g.clear_sickness(id);
    assert!(go(&mut g, 0, ability(id, 1, perm(isle))));
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.definition.name, c.definition.activated_abilities.len()), ("Island", 2));
}

/// "Exile all attacking creatures target player controls": one out of reach stops it.
#[test]
fn settle_the_wreckage_targets() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    attack(&mut g, &[bear], 0);
    let id = g.add_card_to_hand(0, printed(catalog::settle_the_wreckage()));
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(id, Some(Target::Player(1)))));
    drain_stack(&mut g);
    assert!(exiled(&g, bear));
}

/// The token's haste is copiable: a copy of it has haste too.
#[test]
fn splinter_twins_haste_is_part_of_the_copy() {
    let d = printed(catalog::splinter_twin());
    let text = format!("{:?}", d.static_abilities[0].effect);
    assert!(text.contains("extra_keywords: [Haste]") && !text.contains("GrantKeyword"));
}

/// Every other card revealed is exiled, a life for each, and it digs all the way.
#[test]
fn spoils_of_the_vault_digs_on() {
    let mut g = game(2);
    g.players[0].library.clear();
    for _ in 0..12 {
        g.add_card_to_library(0, catalog::island());
    }
    let find = g.add_card_to_library(0, catalog::black_lotus());
    script(&mut g, vec![DecisionAnswer::NamedCard("Black Lotus".into())]);
    assert!(cast(&mut g, 0, printed(catalog::spoils_of_the_vault()), None, vec![], None, None));
    assert_eq!((held(&g, 0, find), g.exile.len(), g.players[0].life), (true, 12, 8));
}

/// "Sacrifice it unless you pay its mana cost reduced by {2}."
#[test]
fn flash_bills_the_creature() {
    for pays in [false, true] {
        let mut g = game(2);
        let wurm = g.add_card_to_hand(0, catalog::craw_wurm());
        let id = g.add_card_to_hand(0, catalog::flash());
        pool(&mut g, 0, 0, 0);
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 2);
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, if pays { 4 } else { 3 });
        script(&mut g, vec![DecisionAnswer::Cards(vec![wurm]), DecisionAnswer::Bool(true)]);
        g.active_player_idx = 0;
        assert!(act(&mut g, 0, plain(id, None)));
        drain_stack(&mut g);
        assert_eq!((on_board(&g, wurm), buried(&g, 0, wurm)), (pays, !pays));
    }
}

/// Stinkweed Imp has no deathtouch: damage outside combat destroys nothing.
#[test]
fn stinkweed_imp_wants_combat() {
    let mut g = game(2);
    let imp = g.add_card_to_battlefield(0, printed(catalog::stinkweed_imp()));
    assert!(!has(&g, imp, &Keyword::Deathtouch));
    let wurm = g.add_card_to_battlefield(1, catalog::craw_wurm());
    does(&mut g, 0, Effect::DealDamageFrom { source: Selector::ExactObjects(vec![imp]), to: Selector::Target(0), amount: Value::ONE }, perm(wurm));
    assert!(on_board(&g, wurm));
    g.active_player_idx = 1;
    attack(&mut g, &[wurm], 0);
    block(&mut g, &[(imp, wurm)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert!(!on_board(&g, wurm));
}

/// Codie's card stays in exile, castable this turn; what costs as much isn't it.
#[test]
fn codie_leaves_the_card_in_exile() {
    let mut g = game(2);
    g.players[0].library.clear();
    for d in [catalog::fork(), catalog::lightning_bolt(), catalog::island()] {
        g.add_card_to_library(0, d);
    }
    let codie = g.add_card_to_battlefield(0, printed(catalog::codie_vociferous_codex()));
    g.clear_sickness(codie);
    assert!(go(&mut g, 0, ability(codie, 0, None)));
    let two = g.add_card_to_hand(0, catalog::lightning_helix());
    assert!(go(&mut g, 0, plain(two, Some(Target::Player(1)))));
    assert_eq!(g.exile.iter().map(|c| c.definition.name).collect::<Vec<_>>(), ["Lightning Bolt"]);
    assert!(g.exile.iter().any(|c| c.may_play_until.is_some()) && g.players[0].hand.is_empty());
}

/// Lumaret's Favor triggers with no life gained, and asks as it resolves.
#[test]
fn lumarets_favor_asks_later() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    put_on_stack(&mut g, 0, printed(catalog::lumarets_favor()), perm(bear));
    assert_eq!(g.stack.len(), 2);
    does(&mut g, 0, Effect::GainLife { who: Selector::You, amount: Value::ONE }, None);
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (6, 10));
}

/// Casualty 1 is a cost: the creature is gone as the spell is cast.
#[test]
fn silverquill_gives_casualty() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, printed(catalog::silverquill_the_disputant()));
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(g.casualty_for(0, &catalog::lightning_bolt()), Some(1));
    assert_eq!(g.casualty_for(0, &catalog::grizzly_bears()), None);
    let id = g.add_card_to_hand(0, catalog::lightning_bolt());
    let cast = GameAction::CastSpellCasualty {
        card_id: id,
        sacrifice: bear,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(go(&mut g, 0, cast));
    assert_eq!((g.players[1].life, on_board(&g, bear)), (14, false));
}

/// "Two target creatures" are two.
#[test]
fn switcheroo_wants_two() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::serra_angel());
    assert!(!cast(&mut g, 0, printed(catalog::switcheroo()), perm(a), vec![Target::Permanent(a)], None, None));
    assert!(cast(&mut g, 0, printed(catalog::switcheroo()), perm(a), vec![Target::Permanent(b)], None, None));
    assert_eq!(g.battlefield_find(b).unwrap().controller, 0);
}

/// Spell mastery is asked as something would counter it (CR 611.3a).
#[test]
fn exquisite_firecraft_counts_as_it_is_countered() {
    for cards in [1, 2] {
        let mut g = game(2);
        for _ in 0..cards {
            g.add_card_to_graveyard(0, catalog::lightning_bolt());
        }
        let id = put_on_stack(&mut g, 0, printed(catalog::exquisite_firecraft()), Some(Target::Player(1)));
        if cards == 2 {
            g.players[0].graveyard.pop();
        } else {
            g.add_card_to_graveyard(0, catalog::shock());
        }
        put_on_stack(&mut g, 1, catalog::counterspell(), perm(id));
        drain_stack(&mut g);
        assert_eq!(g.players[1].life, if cards == 2 { 20 } else { 16 });
    }
}

/// An empty library gives Chandra no card to cast, and so 2 damage.
#[test]
fn chandra_without_a_library() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, printed(catalog::chandra_torch_of_defiance()));
    g.players[0].library.clear();
    assert!(go(&mut g, 0, GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: 0, target: None, x_value: None }));
    assert_eq!(g.players[1].life, 18);
}

/// Overloaded, Teleportal reaches a creature that came after it.
#[test]
fn teleportal_overloaded_reaches_later_creatures() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, printed(catalog::teleportal()));
    assert!(go(&mut g, 0, alt(id, None, None)));
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(has(&g, late, &Keyword::Unblockable) && pt(&g, late) == (2, 2));
}

/// Gemstone Caverns: not for the starting player; a luck counter and a card from hand for another.
#[test]
fn gemstone_caverns_is_for_the_draw() {
    for starter in [0, 1] {
        let mut g = game(2);
        g.starting_player = starter;
        let id = g.add_card_to_hand(0, printed(catalog::gemstone_caverns()));
        let spare = g.add_card_to_hand(0, catalog::forest());
        g.fire_start_of_game_effects();
        assert_eq!((on_board(&g, id), exiled(&g, spare)), (starter == 1, starter == 1));
        if starter == 1 {
            assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Luck), 1);
        }
    }
}

// ── The engine's ────────────────────────────────────────────────────────────

/// Hushbringer: a creature's leaving that is a dying triggers nothing, an artifact's does.
#[test]
fn hushbringer_hushes_leaving_by_death_alone() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hushbringer());
    let thragtusk = g.add_card_to_battlefield(0, catalog::thragtusk());
    slain(&mut g, thragtusk);
    assert!(named(&g, 0, "Beast").is_empty());
    let thragtusk = g.add_card_to_battlefield(0, catalog::thragtusk());
    does(&mut g, 0, Effect::Exile { what: Selector::Target(0) }, perm(thragtusk));
    drain_stack(&mut g);
    assert_eq!(named(&g, 0, "Beast").len(), 1);
    let star = g.add_card_to_battlefield(0, catalog::chromatic_star());
    let held = g.players[0].hand.len();
    slain(&mut g, star);
    assert_eq!(g.players[0].hand.len(), held + 1);
}

/// Reflector Mage names what it was on the battlefield: a Clone's copied name.
#[test]
fn reflector_mage_names_the_copy() {
    let mut g = game(2);
    let model = g.add_card_to_battlefield(1, catalog::serra_angel());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let copy = Effect::BecomeCopyOfFor {
        what: Selector::Target(0),
        source: Selector::ExactObjects(vec![model]),
        duration: crabomination::effect::Duration::Permanent,
        non_legendary: false,
    };
    does(&mut g, 1, copy, perm(bear));
    does(&mut g, 0, Effect::Exile { what: Selector::Target(0) }, perm(model));
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(bear))]);
    play(&mut g, 0, catalog::reflector_mage(), None);
    assert!(held(&g, 1, bear));
    assert_eq!(g.players[0].seats_cant_cast_named, [(1, "Serra Angel".to_string())]);
}

/// CR 604.3 — a Tarmogoyf exiled with Duplicant has the size its text gives it there.
#[test]
fn duplicant_of_a_tarmogoyf() {
    let mut g = game(2);
    for d in [catalog::forest(), catalog::lightning_bolt(), catalog::sol_ring()] {
        g.add_card_to_graveyard(1, d);
    }
    let goyf = g.add_card_to_battlefield(1, catalog::tarmogoyf());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let id = play(&mut g, 0, catalog::duplicant(), None);
    assert!(exiled(&g, goyf));
    assert_eq!(pt(&g, id), (3, 4));
}

/// Two Gather Specimens, one each: the creature stays where it was going (CR 616.1f).
#[test]
fn two_gather_specimens_cancel() {
    let mut g = game(2);
    play(&mut g, 0, catalog::gather_specimens(), None);
    play(&mut g, 1, catalog::gather_specimens(), None);
    let bear = play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// Searing Blood hits whoever has the creature as it dies.
#[test]
fn searing_blood_follows_control() {
    let mut g = game(3);
    let wurm = g.add_card_to_battlefield(1, catalog::craw_wurm());
    play(&mut g, 0, catalog::searing_blood(), perm(wurm));
    does(&mut g, 2, Effect::GainControl { what: Selector::Target(0), to: None, duration: crabomination::effect::Duration::Permanent }, perm(wurm));
    slain(&mut g, wurm);
    assert_eq!((g.players[1].life, g.players[2].life), (20, 17));
}

/// Nobody wins or loses Mana Clash's flips.
#[test]
fn mana_clash_has_no_winner() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, catalog::chance_encounter());
    play(&mut g, 0, catalog::mana_clash(), Some(Target::Player(1)));
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Luck), 0);
}

/// One Illusion an owner, of all that owner's cards.
#[test]
fn skyclave_apparition_adds_them_up() {
    let mut g = game(2);
    let (a, b) = (g.add_card_to_battlefield(1, catalog::grizzly_bears()), g.add_card_to_battlefield(1, catalog::hill_giant()));
    let id = g.add_card_to_battlefield(0, catalog::skyclave_apparition());
    let take = catalog::skyclave_apparition().triggered_abilities[0].effect.clone();
    for t in [a, b] {
        let e = g.resolve_effect(&take, &EffectContext::for_trigger(id, 0, perm(t), 0)).unwrap();
        g.dispatch_triggers_for_events(&e);
    }
    slain(&mut g, id);
    let made = named(&g, 1, "Illusion");
    assert_eq!(made.len(), 1);
    assert_eq!(pt(&g, made[0]), (6, 6));
}

/// A red source painted white since isn't a red source (CR 609.7b).
#[test]
fn forge_tenders_shield_asks_again() {
    for painted in [false, true] {
        let mut g = game(2);
        let foe = g.add_card_to_battlefield(1, catalog::hill_giant());
        let id = g.add_card_to_battlefield(0, catalog::burrenton_forge_tender());
        assert!(go(&mut g, 0, ability(id, 0, None)));
        if painted {
            let white = Effect::BecomeColor {
                what: Selector::Target(0),
                colors: vec![crabomination::mana::Color::White],
                duration: crabomination::effect::Duration::Permanent,
                additive: false,
            };
            does(&mut g, 1, white, perm(foe));
        }
        let hit = Effect::DealDamageFrom {
            source: Selector::ExactObjects(vec![foe]),
            to: Selector::Player(PlayerRef::Seat(0)),
            amount: Value::Const(3),
        };
        does(&mut g, 1, hit, None);
        assert_eq!(g.players[0].life, if painted { 17 } else { 20 });
    }
}

/// Balance: lands, then hands, then creatures.
#[test]
fn balance_goes_in_order() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::forest());
    play(&mut g, 0, catalog::balance(), None);
    assert!(g.battlefield.iter().all(|c| !c.definition.is_creature()));
    assert!(g.players[1].hand.is_empty());
}

/// Ashiok's -X finds what the -10 exiled.
#[test]
fn ashiok_uses_the_whole_exile() {
    let mut g = game(2);
    let dead = g.add_card_to_graveyard(1, catalog::hill_giant());
    let id = g.add_card_to_battlefield(0, catalog::ashiok_nightmare_weaver());
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 20);
    let use_it = |i, x| GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: i, target: None, x_value: x };
    assert!(go(&mut g, 0, use_it(2, None)));
    assert!(exiled(&g, dead));
    main_of(&mut g, 0);
    assert!(go(&mut g, 0, use_it(1, Some(4))));
    assert_eq!(g.battlefield_find(dead).map(|c| c.controller), Some(0));
}

/// A face-down card in exile is no instant.
#[test]
fn crackling_drake_cant_see_a_face_down_card() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, catalog::crackling_drake());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    does(&mut g, 0, Effect::ExileFaceDown { body: Box::new(Effect::Exile { what: Selector::ExactObjects(vec![bolt]) }) }, None);
    assert_eq!(pt(&g, id), (0, 4));
    let shock = g.add_card_to_hand(0, catalog::shock());
    does(&mut g, 0, Effect::Move { what: Selector::ExactObjects(vec![shock]), to: ZoneDest::Exile }, None);
    assert_eq!(pt(&g, id), (1, 4));
}

/// Ambitious Augmenter's counters go on each of a doubler's two tokens.
#[test]
fn counters_of_the_departed_go_on_each() {
    let mut g = game(2);
    let gone = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(gone).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    let (a, b) = (g.add_card_to_battlefield(0, catalog::ornithopter()), g.add_card_to_battlefield(0, catalog::ornithopter()));
    let shift = Effect::MoveAllCounters { from: Selector::Target(0), to: Selector::ExactObjects(vec![a, b]) };
    let destroy = Effect::Destroy { what: Selector::Target(0) };
    does(&mut g, 0, Effect::Seq(vec![destroy, shift]), perm(gone));
    assert_eq!((pt(&g, a), pt(&g, b)), ((2, 4), (2, 4)));
    let _ = (R::Any, Zone::Hand);
}

/// Mind Roots' controller names the land, or none; Endurance bottoms the graveyard, leaving the library's order; the
/// Mightstone's mana pays for any ability.
#[test]
fn three_more_printed_texts() {
    let mut g = game(2);
    let mine = [catalog::island(), catalog::swamp()].map(|d| g.add_card_to_hand(1, d));
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Discard(mine.to_vec()), DecisionAnswer::Cards(vec![mine[1]])]));
    assert!(cast(&mut g, 0, printed(catalog::mind_roots()), Some(Target::Player(1)), vec![], None, None));
    assert_eq!((on_board(&g, mine[0]), on_board(&g, mine[1])), (false, true));

    let mut g = game(2);
    let had: Vec<_> = (0..4).map(|_| g.add_card_to_library(1, catalog::plains())).collect();
    let dead = g.add_card_to_graveyard(1, catalog::shock());
    let trigger = printed(catalog::endurance()).triggered_abilities[0].effect.clone();
    does(&mut g, 0, trigger, Some(Target::Player(1)));
    let now: Vec<_> = g.players[1].library.iter().map(|c| c.id).collect();
    let at = |id| now.iter().position(|c| *c == id).unwrap();
    assert!(had.iter().all(|c| at(*c) < at(dead)) && had.windows(2).all(|w| at(w[0]) + 1 == at(w[1]) || at(w[1]) + 1 == at(w[0])));

    let mut g = game(2);
    let stone = g.add_card_to_battlefield(0, printed(catalog::the_mightstone_and_weakstone()));
    let idol = g.add_card_to_battlefield(0, catalog::blind_seer());
    assert!(go(&mut g, 0, ability(stone, 0, None)));
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    assert!(go(&mut g, 0, ability(idol, 0, perm(idol))));
}

/// CR 702.103a — "Bestow—{R}, Collect evidence 6": from hand or graveyard, exiling other cards; without them, neither.
#[test]
fn detectives_phoenix_bestows_from_the_graveyard() {
    let mut g = game(2);
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let (yard, hand) = (g.add_card_to_graveyard(0, printed(catalog::detectives_phoenix())), g.add_card_to_hand(0, printed(catalog::detectives_phoenix())));
    let bestow = |card_id| GameAction::CastBestow { card_id, target: perm(host), additional_targets: vec![], mode: None, x_value: None };
    // The other Phoenix is only three mana value of evidence.
    assert!(!go(&mut g, 0, bestow(yard)) && !go(&mut g, 0, bestow(hand)));
    let clue = g.add_card_to_graveyard(0, catalog::craw_wurm());
    assert!(go(&mut g, 0, bestow(yard)));
    assert!(exiled(&g, clue) && !exiled(&g, yard));
    assert_eq!((g.battlefield_find(yard).unwrap().attached_to, pt(&g, host)), (Some(host), (4, 4)));
    assert!(!go(&mut g, 0, bestow(hand)), "the evidence is spent");
    slain(&mut g, host);
    assert_eq!(pt(&g, yard), (2, 2), "a creature again (CR 702.103f)");
}

/// Oracle's Gift: "put X +1/+1 counters on each Fractal you control", the old one too. Ral: any number of target players.
#[test]
fn jadzi_and_ral_read_the_whole_table() {
    let mut g = game(3);
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(old).unwrap().definition_make_mut().subtypes.creature_types = vec![crabomination::card::CreatureType::Fractal];
    let gift = printed(catalog::jadzi_steward_of_fate()).prepare_spell.unwrap().effect.clone();
    let e = g.resolve_effect(&gift, &EffectContext::for_spell(0, None, 0, 2)).unwrap();
    g.dispatch_triggers_for_events(&e);
    g.check_state_based_actions();
    assert_eq!(pt(&g, old), (4, 4));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).map(|c| pt(&g, c.id)).collect::<Vec<_>>(), [(2, 2), (2, 2)]);

    let ral = g.add_card_to_battlefield(0, printed(catalog::ral_zarek_guest_lecturer()));
    g.battlefield_find_mut(ral).unwrap().add_counters(CounterType::Loyalty, 3);
    for p in 0..3 {
        g.add_card_to_hand(p, catalog::island());
    }
    let had: Vec<_> = g.players.iter().map(|p| p.hand.len()).collect();
    let chosen = Some(Target::Player(1));
    assert!(go(&mut g, 0, GameAction::ActivateLoyaltyAbility { card_id: ral, ability_index: 1, target: chosen, x_value: None }));
    let now: Vec<_> = g.players.iter().map(|p| p.hand.len()).collect();
    assert_eq!(now, [had[0], had[1] - 1, had[2] - 1], "a headless seat names both opponents, never itself");
}
