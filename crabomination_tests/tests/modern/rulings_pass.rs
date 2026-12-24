//! Seated cards held to their Scryfall rulings (the rulings pass over pod seat
//! ranks 301-450). Each test names the ruling or Oracle line it pins.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::*;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::mana::Color;
use crabomination::TurnStep;
use crabomination::card::Keyword;
use crabomination::effect::{Effect, PlayerRef, Value};

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn activate(g: &mut GameState, card_id: CardId, ability_index: usize, target: Option<Target>) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::ActivateAbility {
        card_id,
        ability_index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
}

/// Ghostly Flicker: "return those cards to the battlefield under your control"
/// — a stolen creature blinked stays yours.
#[test]
fn ghostly_flicker_keeps_stolen_permanents() {
    let mut g = main_phase();
    let stolen = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    let mine = g.add_card_to_battlefield(0, catalog::hill_giant());
    let spell = g.add_card_to_hand(0, catalog::ghostly_flicker());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(stolen)),
        additional_targets: vec![Target::Permanent(mine)],
        mode: None,
        x_value: None,
    })
    .expect("Ghostly Flicker");
    drain_stack(&mut g);
    let bear = g.battlefield.iter().find(|c| c.definition.name == "Grizzly Bears").expect("back");
    assert_eq!((bear.owner, bear.controller), (1, 0));
}

/// Scrap Trawler: "or another artifact you control is put into a graveyard"
/// — a noncreature artifact (Mind Stone) dying returns a lesser one.
#[test]
fn scrap_trawler_sees_a_noncreature_artifact_die() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::scrap_trawler());
    let stone = g.add_card_to_battlefield(0, catalog::mind_stone());
    let thopter = g.add_card_to_graveyard(0, catalog::ornithopter());
    let mut ev = Vec::new();
    g.destroy_permanent(stone, false, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == thopter), "Ornithopter (MV 0) returned");
}

/// Mystic Forge: you "cast" artifact and colorless spells from the top — never
/// play a land from there (2019-07-12 ruling).
#[test]
fn mystic_forge_does_not_play_lands_from_the_top() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::mystic_forge());
    let land = g.add_card_to_library(0, catalog::seat_of_the_synod());
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(land), "on top");
    assert!(g.perform_action(GameAction::PlayLand(land)).is_err());
}

/// Valakut: CR 603.4 — rechecked on resolution (2009-10-01 ruling): with a
/// Mountain gone in response, no damage.
#[test]
fn valakut_rechecks_its_mountains_on_resolution() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::valakut_the_molten_pinnacle());
    let first = g.add_card_to_battlefield(0, catalog::mountain());
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let sixth = g.add_card_to_battlefield(0, catalog::mountain());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: sixth }]);
    assert_eq!(g.stack.len(), 1, "six Mountains as it entered");
    let mut ev = Vec::new();
    g.destroy_permanent(first, false, &mut ev);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20, "five Mountains on resolution");
}

/// Grand Abolisher locks abilities of creatures — an animated Mutavault is
/// one (computed type, not the printed land).
#[test]
fn grand_abolisher_locks_an_animated_manland() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::grand_abolisher());
    let vault = g.add_card_to_battlefield(1, catalog::mutavault());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add_colorless(1);
    activate(&mut g, vault, 1, None).expect("a land's ability is not locked");
    drain_stack(&mut g);
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add_colorless(1);
    assert!(activate(&mut g, vault, 1, None).is_err(), "now a creature's");
}

/// Underworld Breach: a card with no mana cost has an unpayable escape cost
/// (2020-01-24 ruling).
#[test]
fn underworld_breach_cannot_escape_a_card_without_a_mana_cost() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::underworld_breach());
    let vision = g.add_card_to_graveyard(0, catalog::ancestral_vision());
    let fodder: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())).collect();
    assert!(g
        .perform_action(GameAction::CastEscape {
            card_id: vision,
            exile_cards: fodder,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err());
}

/// Mangara of Corondor: gone before resolution, the target is still exiled and
/// Mangara isn't exiled from the zone it's in (2021-03-19 ruling).
#[test]
fn mangara_left_in_response_stays_in_the_graveyard() {
    let mut g = main_phase();
    let mangara = g.add_card_to_battlefield(0, catalog::mangara_of_corondor());
    g.clear_sickness(mangara);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    activate(&mut g, mangara, 0, Some(Target::Permanent(bear))).expect("tap");
    let mut ev = Vec::new();
    g.destroy_permanent(mangara, false, &mut ev);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the target is exiled");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == mangara), "Mangara stays put");
}

/// Mystical Tutor: "then shuffle and put that card on top" — one action
/// (2016-06-08 ruling): the rest of the library is shuffled.
#[test]
fn mystical_tutor_shuffles_before_topping() {
    let mut g = main_phase();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    for _ in 0..30 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(0, catalog::hill_giant());
    }
    let before: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).filter(|id| *id != bolt).collect();
    let tutor = g.add_card_to_hand(0, catalog::mystical_tutor());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell { card_id: tutor, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Mystical Tutor");
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(bolt), "on top");
    let after: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).filter(|id| *id != bolt).collect();
    assert_ne!(before, after, "the rest was shuffled");
}

/// Archivist of Oghma: "whenever an opponent searches THEIR library" — your
/// Bribery searching the Archivist's controller's library triggers nothing
/// (2022-06-10 ruling); your Demonic Tutor does.
#[test]
fn archivist_of_oghma_ignores_a_search_of_another_library() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::archivist_of_oghma());
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::grizzly_bears());
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let hand = g.players[1].hand.len();
    let bribery = g.add_card_to_hand(0, catalog::bribery());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell { card_id: bribery, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Bribery");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Grizzly Bears"), "Bribery found a creature");
    assert_eq!(g.players[1].hand.len(), hand, "no trigger");
    let tutor = g.add_card_to_hand(0, catalog::demonic_tutor());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: tutor, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Demonic Tutor");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand + 1, "an opponent searched their own library");
}

/// CR 603.4 — an intervening "if" kept only in the trigger's filter is still
/// checked on resolution (`shortcut::recheck_filter`): Bloodhall Priest enters
/// with an empty hand, a card arrives in response, no damage.
#[test]
fn bloodhall_priest_rechecks_an_empty_hand_on_resolution() {
    let mut g = main_phase();
    g.players[0].hand.clear();
    let priest = g.add_card_to_hand(0, catalog::bloodhall_priest());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: priest, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Bloodhall Priest");
    g.resolve_top_of_stack().expect("the Priest resolves");
    assert_eq!(g.stack.len(), 1, "empty hand as it entered");
    g.add_card_to_hand(0, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (20, 20), "a card in hand on resolution");
}

/// Craterhoof Behemoth: "creatures you control gain trample and get +X/+X".
#[test]
fn craterhoof_grants_trample() {
    use crabomination::card::Keyword;
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hoof = g.add_card_to_hand(0, catalog::craterhoof_behemoth());
    g.players[0].mana_pool.add(Color::Green, 3);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell { card_id: hoof, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Craterhoof");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert!(cp.keywords().contains(&Keyword::Trample));
    assert_eq!(cp.power, 4, "+2/+2 for two creatures");
}

/// Bolas's Citadel may be one of the ten sacrificed permanents (2019-05-03).
#[test]
fn bolass_citadel_can_sacrifice_itself() {
    let mut g = main_phase();
    let citadel = g.add_card_to_battlefield(0, catalog::bolass_citadel());
    for _ in 0..9 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    activate(&mut g, citadel, 0, None).expect("nine others and itself");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 10);
    assert!(g.battlefield_find(citadel).is_none(), "the Citadel went too");
}

/// Curiosity: "you" and "an opponent" are the Aura's controller's
/// (2011-09-22, 2023-09-01 rulings): on an opponent's creature that hits you,
/// nobody draws.
#[test]
fn curiosity_reads_its_own_controller() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = main_phase();
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::curiosity());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(theirs);
    for p in 0..2 {
        g.add_card_to_library(p, catalog::island());
    }
    let hands = (g.players[0].hand.len(), g.players[1].hand.len());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    let ctx = crabomination::game::effects::EffectContext::for_ability(theirs, 1, None);
    let mut ev = Vec::new();
    let hit = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(0)), amount: Value::ONE };
    ev.extend(g.resolve_effect(&hit, &ctx).unwrap());
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 19, "the Bears hit the Aura's controller");
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), hands, "no one draws");
}

/// Birgi: "you don't lose this mana as steps and phases end".
#[test]
fn birgi_mana_survives_a_step() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::birgi_god_of_storytelling());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Bolt");
    drain_stack(&mut g);
    g.empty_mana_pools();
    assert_eq!(g.players[0].mana_pool.total(), 1, "Birgi's {{R}} kept");
}

/// Aetherflux Reservoir: "1 life for each spell you've cast this turn" — an
/// opponent's spells don't count.
#[test]
fn aetherflux_counts_only_your_spells() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::aetherflux_reservoir());
    let theirs = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: theirs, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("their Bolt");
    g.priority.player_with_priority = 0;
    let mine = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: mine, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("my Bolt");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 21, "one spell of mine");
}

/// Jace, Wielder of Mysteries: +1 mills two and draws a card; −8 draws seven
/// "then if your library has no cards in it, you win" (2019-05-03 rulings).
#[test]
fn jace_wielder_draws_on_plus_one_and_wins_on_minus_eight() {
    let mut g = main_phase();
    let jace = g.add_card_to_battlefield(0, catalog::jace_wielder_of_mysteries());
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: Some(Target::Player(0)), x_value: None })
        .expect("+1");
    drain_stack(&mut g);
    assert_eq!((g.players[0].hand.len(), g.players[0].library.len()), (hand + 1, 7));
    let mut g2 = main_phase();
    let jace = g2.add_card_to_battlefield(0, catalog::jace_wielder_of_mysteries());
    g2.battlefield_find_mut(jace).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 8);
    for _ in 0..7 {
        g2.add_card_to_library(0, catalog::island());
    }
    g2.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 1, target: None, x_value: None })
        .expect("-8");
    drain_stack(&mut g2);
    assert_eq!(g2.game_over, Some(Some(0)), "seven drawn, library empty: you win");
}

/// Mox Amber reads the legendaries' current colors (CR 613 layer 5): a blue
/// legend under Shifting Sky (red) taps the Mox for {R}, not {U}.
#[test]
fn mox_amber_reads_computed_colors() {
    let mut g = main_phase();
    let mox = g.add_card_to_battlefield(0, catalog::mox_amber());
    g.add_card_to_battlefield(0, catalog::svyelun_of_sea_and_sky());
    let sky = g.add_card_to_battlefield(0, catalog::shifting_sky());
    g.battlefield_find_mut(sky).unwrap().chosen_color = Some(Color::Red);
    activate(&mut g, mox, 0, None).expect("Mox Amber");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 0);
}

// ── The rulings pass over pod seat ranks 451-650 ────────────────────────────

fn cast(g: &mut GameState, card_id: CardId, target: Option<Target>) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
}

/// Gemstone Caverns: "If it has a luck counter on it, instead add one mana
/// of any color" — the counter stays, so every tap is colored.
#[test]
fn gemstone_caverns_keeps_its_luck_counter() {
    let mut g = main_phase();
    let cave = g.add_card_to_battlefield(0, catalog::gemstone_caverns());
    g.battlefield_find_mut(cave).unwrap().add_counters(crabomination::card::CounterType::Charge, 1);
    for _ in 0..2 {
        g.battlefield_find_mut(cave).unwrap().tapped = false;
        activate(&mut g, cave, 1, None).expect("tap for a color");
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].mana_pool.total(), 2);
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 0, "both colored");
}

/// Vanquisher's Banner: "whenever you cast a creature spell of the chosen
/// type" — a Kindred Faerie enchantment (Bitterblossom) draws nothing.
#[test]
fn vanquishers_banner_ignores_kindred_noncreature_spells() {
    let mut g = main_phase();
    let banner = g.add_card_to_battlefield(0, catalog::vanquishers_banner());
    g.battlefield_find_mut(banner).unwrap().chosen_creature_type = Some(crabomination::card::CreatureType::Faerie);
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let hand = g.players[0].hand.len();
    let bb = g.add_card_to_hand(0, catalog::bitterblossom());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, bb, None).expect("Bitterblossom");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand, "no draw for a noncreature spell");
    let sprite = g.add_card_to_hand(0, catalog::spellstutter_sprite());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, sprite, None).expect("Spellstutter Sprite");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "a Faerie creature spell draws");
}

/// Ghalta: "the total power of creatures you control" reads computed types —
/// an animated Mutavault's 2 power counts.
#[test]
fn ghalta_counts_an_animated_manland() {
    let mut g = main_phase();
    let vault = g.add_card_to_battlefield(0, catalog::mutavault());
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, vault, 1, None).expect("animate");
    drain_stack(&mut g);
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::hill_giant());
    }
    // {10}{G}{G} - (12 + 2) → {G}{G}.
    let ghalta = g.add_card_to_hand(0, catalog::ghalta_primal_hunger());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(&mut g, ghalta, None).expect("Ghalta for {G}{G}");
}

/// Spark Double copying a planeswalker creature (Gideon Blackblade on your
/// turn) gets both counters (2019-05-03).
#[test]
fn spark_double_gets_both_counters_on_a_planeswalker_creature() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::gideon_blackblade());
    let sd = g.add_card_to_hand(0, catalog::spark_double());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, sd, None).expect("Spark Double");
    drain_stack(&mut g);
    let copy = g.battlefield_find(sd).expect("on the battlefield");
    use crabomination::card::CounterType;
    assert_eq!(copy.counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(copy.counter_count(CounterType::Loyalty), 5, "four printed + one");
}

/// Secret Rendezvous: "You and target opponent" — you can't target yourself.
#[test]
fn secret_rendezvous_targets_an_opponent() {
    let mut g = main_phase();
    let sr = g.add_card_to_hand(0, catalog::secret_rendezvous());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(1);
    assert!(cast(&mut g, sr, Some(Target::Player(0))).is_err());
}

/// Kenrith's Transformation: "It loses all other card types" — an enchanted
/// artifact creature is no longer an artifact.
#[test]
fn kenriths_transformation_strips_card_types() {
    let mut g = main_phase();
    let thopter = g.add_card_to_battlefield(1, catalog::ornithopter());
    let kt = g.add_card_to_hand(0, catalog::kenriths_transformation());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::forest());
    }
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, kt, Some(Target::Permanent(thopter))).expect("Kenrith's Transformation");
    drain_stack(&mut g);
    let types = g.computed_permanent(thopter).unwrap().card_types().clone();
    assert_eq!(types, vec![crabomination::card::CardType::Creature]);
}

/// Thassa's Oracle: "up to one of them on top ... the rest on the bottom" —
/// with devotion 2 over a ten-card library, one of the top two is bottomed.
#[test]
fn thassas_oracle_bottoms_the_rest() {
    let mut g = main_phase();
    let ids: Vec<CardId> = (0..10).map(|_| g.add_card_to_library(0, catalog::island())).collect();
    let oracle = g.add_card_to_hand(0, catalog::thassas_oracle());
    g.players[0].mana_pool.add(Color::Blue, 2);
    cast(&mut g, oracle, None).expect("Thassa's Oracle");
    drain_stack(&mut g);
    let lib: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).collect();
    assert_eq!(lib.len(), 10);
    assert_eq!(lib[1..9], ids[2..10], "cards 3-10 move up one");
    assert!(ids[..2].contains(&lib[9]), "one of the top two is on the bottom");
}

/// Selvala: "if its power is greater than each other creature's power" — a
/// tie with Selvala (2) draws nothing; a 3-power creature does.
#[test]
fn selvala_needs_strictly_greatest_power() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::selvala_heart_of_the_wilds());
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::forest());
    }
    let hand = g.players[1].hand.len();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: bear }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand, "2 ties Selvala's 2");
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: giant }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand + 1);
}

/// Bident of Thassa: "Creatures your opponents control attack this turn if
/// able" is a rule for the turn (CR 508.1d), so a creature the opponent gets
/// after the activation must attack too.
#[test]
fn bident_of_thassa_binds_creatures_that_arrive_later() {
    let mut g = main_phase();
    g.active_player_idx = 1;
    let bident = g.add_card_to_battlefield(0, catalog::bident_of_thassa());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, bident, 0, None).expect("Bident");
    drain_stack(&mut g);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    assert!(g.declare_attackers(vec![]).is_err(), "the Bear must attack");
    g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(0) }]).expect("attacks");
}

/// CR 702.112a — renown is an intervening "if": a renowned creature's combat
/// damage puts no trigger on the stack.
#[test]
fn renown_does_not_trigger_once_renowned() {
    let mut g = main_phase();
    let soldier = g.add_card_to_battlefield(0, catalog::consuls_lieutenant());
    g.battlefield_find_mut(soldier).unwrap().renowned = true;
    g.fire_combat_damage_to_player_triggers(soldier, 1, 2);
    assert!(g.stack.is_empty());
}

/// Ray of Frost: CR 603.4 — "if enchanted creature is red": on a green
/// creature the ETB never triggers.
#[test]
fn ray_of_frost_does_not_trigger_on_a_nonred_creature() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ray = g.add_card_to_hand(0, catalog::ray_of_frost());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, ray, Some(Target::Permanent(bear))).expect("Ray of Frost");
    g.resolve_top_of_stack().expect("the Aura resolves");
    assert!(g.stack.is_empty(), "no trigger");
    assert_eq!(g.battlefield_find(ray).and_then(|c| c.attached_to), Some(bear));
}

/// Spark Double "enters with" its counter (CR 614.1c), not via a trigger: a
/// copy of Walking Ballista (0/0) survives state-based actions as a 1/1.
#[test]
fn spark_double_copy_of_a_zero_zero_survives() {
    let mut g = main_phase();
    let ballista = g.add_card_to_battlefield(0, catalog::walking_ballista());
    g.battlefield_find_mut(ballista).unwrap().add_counters(crabomination::card::CounterType::PlusOnePlusOne, 2);
    let sd = g.add_card_to_hand(0, catalog::spark_double());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, sd, None).expect("Spark Double");
    drain_stack(&mut g);
    let copy = g.battlefield_find(sd).expect("survived as a 1/1");
    assert_eq!(copy.counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
}

// ── The rulings pass over pod seat ranks 651-850 ────────────────────────────

/// Force of Negation: "If that spell is countered this way, exile it instead
/// of putting it into its owner's graveyard."
#[test]
fn force_of_negation_exiles_what_it_counters() {
    let mut g = main_phase();
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 1);
    cast(&mut g, bolt, Some(Target::Player(0))).expect("Bolt");
    let fon = g.add_card_to_hand(0, catalog::force_of_negation());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, fon, Some(Target::Permanent(bolt))).expect("Force of Negation");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bolt));
    assert_eq!(g.players[0].life, 20);
}

/// Millikin: "{T}, Mill a card: Add {C}" — the mill is a cost, so an empty
/// library can't pay it.
#[test]
fn millikin_cannot_mill_an_empty_library() {
    let mut g = main_phase();
    g.players[0].library.clear();
    let m = g.add_card_to_battlefield(0, catalog::millikin());
    g.clear_sickness(m);
    assert!(activate(&mut g, m, 0, None).is_err());
}

/// Imp's Mischief: "target spell with a single target" — a targetless spell
/// isn't one.
#[test]
fn imps_mischief_needs_a_single_target_spell() {
    let mut g = main_phase();
    let thopter = g.add_card_to_hand(1, catalog::ornithopter());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    cast(&mut g, thopter, None).expect("Ornithopter");
    let imp = g.add_card_to_hand(0, catalog::imps_mischief());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(cast(&mut g, imp, Some(Target::Permanent(thopter))).is_err());
}

/// Rite of Flame: "then add {R} for each card named Rite of Flame in each
/// graveyard" — one in the opponent's graveyard makes it {R}{R}{R}.
#[test]
fn rite_of_flame_counts_every_graveyard() {
    let mut g = main_phase();
    g.add_card_to_graveyard(1, catalog::rite_of_flame());
    let rite = g.add_card_to_hand(0, catalog::rite_of_flame());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, rite, None).expect("Rite of Flame");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 3);
}

/// Cruel Celebrant: "Whenever this creature or another creature or
/// planeswalker you control dies" — a planeswalker's death drains too.
#[test]
fn cruel_celebrant_sees_a_planeswalker_die() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::cruel_celebrant());
    let jace = g.add_card_to_battlefield(0, catalog::jace_beleren());
    let mut ev = Vec::new();
    g.destroy_permanent(jace, false, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (21, 19));
}

/// Runaway Steam-Kin: CR 603.4 — "if this creature has fewer than three
/// +1/+1 counters": at three, a red spell triggers nothing.
#[test]
fn runaway_steam_kin_does_not_trigger_at_three_counters() {
    let mut g = main_phase();
    let kin = g.add_card_to_battlefield(0, catalog::runaway_steam_kin());
    g.battlefield_find_mut(kin).unwrap().add_counters(crabomination::card::CounterType::PlusOnePlusOne, 3);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, bolt, Some(Target::Player(1))).expect("Bolt");
    assert_eq!(g.stack.len(), 1, "only the Bolt");
}

/// Urza's Incubator: "Creature spells of the chosen type cost {2} less" —
/// everyone's, not only its controller's (unlike Herald's Horn).
#[test]
fn urzas_incubator_discounts_every_player() {
    let mut g = main_phase();
    let inc = g.add_card_to_battlefield(0, catalog::urzas_incubator());
    g.battlefield_find_mut(inc).unwrap().chosen_creature_type = Some(crabomination::card::CreatureType::Giant);
    let giant = g.add_card_to_hand(1, catalog::hill_giant());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(1);
    cast(&mut g, giant, None).expect("Hill Giant for {1}{R}");
}

// ── The rulings pass over pod seat ranks 851-1050 ───────────────────────────

/// Veil of Summer has no life-gain lock: an opponent still gains life after it.
#[test]
fn veil_of_summer_does_not_stop_lifegain() {
    let mut g = main_phase();
    let veil = g.add_card_to_hand(0, catalog::veil_of_summer());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast(&mut g, veil, None).expect("Veil of Summer");
    drain_stack(&mut g);
    assert!(!g.players[1].cannot_gain_life_this_turn);
}

/// Suture Priest: "you MAY have that player lose 1 life" — declined, no loss.
#[test]
fn suture_priest_life_loss_is_optional() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::suture_priest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: bear }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20);
}

/// Kaya's Ghostform: "When enchanted permanent dies" — a planeswalker that
/// dies comes back too.
#[test]
fn kayas_ghostform_returns_a_planeswalker() {
    let mut g = main_phase();
    let jace = g.add_card_to_battlefield(0, catalog::jace_beleren());
    let form = g.add_card_to_battlefield(0, catalog::kayas_ghostform());
    g.battlefield_find_mut(form).unwrap().attached_to = Some(jace);
    let mut ev = Vec::new();
    g.destroy_permanent(jace, false, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Jace Beleren"), "returned");
}

// ── The rulings pass over pod seat ranks 1051-1250 ──────────────────────────

/// Helm of the Host: "That token gains haste" — for good, not until end of turn.
#[test]
fn helm_of_the_host_token_keeps_haste() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let helm = g.add_card_to_battlefield(0, catalog::helm_of_the_host());
    g.battlefield_find_mut(helm).unwrap().attached_to = Some(bear);
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    let token = g.battlefield.iter().find(|c| c.is_token && c.definition.name == "Grizzly Bears").map(|c| c.id).expect("token copy");
    g.do_cleanup(&mut Vec::new());
    assert!(g.computed_permanent(token).unwrap().keywords().contains(&crabomination::card::Keyword::Haste));
}

/// Expressive Iteration: you choose which of the other two is exiled (and
/// playable) — here the third card, so the second goes to the bottom.
#[test]
fn expressive_iteration_chooses_the_exiled_card() {
    let mut g = main_phase();
    let a = g.add_card_to_library(0, catalog::lightning_bolt());
    let b = g.add_card_to_library(0, catalog::grizzly_bears());
    let c = g.add_card_to_library(0, catalog::hill_giant());
    g.add_card_to_library(0, catalog::mountain());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(a)), DecisionAnswer::Search(Some(c))]));
    let ei = g.add_card_to_hand(0, catalog::expressive_iteration());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, ei, None).expect("Expressive Iteration");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|x| x.id == a), "picked to hand");
    assert!(g.exile.iter().any(|x| x.id == c), "the chosen card is exiled");
    assert_eq!(g.players[0].library.last().map(|x| x.id), Some(b), "the other is bottomed");
}

/// Chandra, Torch of Defiance +1 (ruling 2026-08-21): cast it as the ability
/// resolves or never; a land can't be cast, so 2 damage to each opponent.
#[test]
fn chandra_torch_of_defiance_casts_during_resolution_or_deals_two() {
    for (land, dmg) in [(false, 0), (true, 2)] {
        let mut g = crabomination::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let top = if land {
            g.add_card_to_library(0, catalog::mountain())
        } else {
            g.add_card_to_library(0, catalog::grizzly_bears())
        };
        g.players[0].mana_pool.add(Color::Green, 2);
        let ch = g.add_card_to_battlefield(0, catalog::chandra_torch_of_defiance());
        g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: ch, ability_index: 0, target: None, x_value: None })
            .expect("+1");
        drain_stack(&mut g);
        assert_eq!((g.players[1].life, g.players[2].life), (20 - dmg, 20 - dmg), "land={land}");
        assert_eq!(g.battlefield.iter().any(|c| c.id == top), !land, "cast as it resolved");
    }
}

/// Twinflame Tyrant: "If a source YOU CONTROL would deal damage to an
/// opponent" — another seat's Bolt at your opponent isn't doubled; yours is.
#[test]
fn twinflame_tyrant_doubles_only_your_sources() {
    let mut g = crabomination::game::multi_player_game(3);
    g.add_card_to_battlefield(0, catalog::twinflame_tyrant());
    for (caster, life) in [(1usize, 17), (0, 11)] {
        g.active_player_idx = caster;
        g.priority.player_with_priority = caster;
        g.step = TurnStep::PreCombatMain;
        let bolt = g.add_card_to_hand(caster, catalog::lightning_bolt());
        g.players[caster].mana_pool.add(Color::Red, 1);
        cast(&mut g, bolt, Some(Target::Player(2))).expect("Bolt");
        drain_stack(&mut g);
        assert_eq!(g.players[2].life, life, "caster {caster}");
    }
}

/// Duelist's Heritage: "you MAY have target attacking creature gain double
/// strike" — on an opponent's attack the bot declines to pump their attacker.
#[test]
fn duelists_heritage_bot_declines_an_opponents_attacker() {
    use crabomination::server::bot::optional_trigger_beneficial;
    let mut g = main_phase();
    let dh = g.add_card_to_battlefield(0, catalog::duelists_heritage());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.battlefield_find_mut(theirs).unwrap().summoning_sick = false;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::DeclareAttackers;
    g.players[0].wants_ui = true;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: theirs, target: AttackTarget::Player(0) }]))
        .expect("attack");
    for _ in 0..8 {
        if g.pending_decision.is_some() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    // The target (their only attacker) is picked, then the "may" is asked.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(theirs)))).expect("target");
    for _ in 0..8 {
        if g.pending_decision.is_some() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert!(g.pending_decision.is_some(), "the may is asked");
    assert!(!optional_trigger_beneficial(&g, dh, "Give target attacking creature double strike?"));
}

/// Shrine of the Forsaken Gods: "Spend this mana only to cast colorless
/// spells" — not on an activated ability.
#[test]
fn shrine_of_the_forsaken_gods_mana_is_spells_only() {
    use crabomination::mana::{SpellKind, SpendRestriction};
    let r = SpendRestriction::ColorlessSpellsOnly;
    assert!(r.allows(&SpellKind { colorless: true, ..Default::default() }));
    assert!(!r.allows(&SpellKind { colorless: true, activating_ability: true, ..Default::default() }));
}

/// Redirect Lightning: "target spell or ability with a single target" — a
/// counterspell aimed at a spell has one.
#[test]
fn redirect_lightning_can_target_a_counterspell() {
    let mut g = main_phase();
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(&mut g, bears, None).expect("Bears");
    let cs = g.add_card_to_hand(1, catalog::counterspell());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Blue, 2);
    cast(&mut g, cs, Some(Target::Permanent(bears))).expect("Counterspell");
    g.priority.player_with_priority = 0;
    let rl = g.add_card_to_hand(0, catalog::redirect_lightning());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: rl,
        target: Some(Target::Permanent(cs)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(r.is_ok(), "a counterspell has a single target: {r:?}");
}

/// Portal to Phyrexia: "It's a Phyrexian in addition to its other types."
#[test]
fn portal_to_phyrexia_makes_the_reanimated_creature_phyrexian() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::portal_to_phyrexia());
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).expect("reanimated");
    assert!(cp.subtypes().creature_types.contains(&crabomination::card::CreatureType::Phyrexian));
}

/// Scourge of Fleets: "where X is the number of Islands YOU control" — the
/// opponent's Islands don't count (the `*AtMostYourCount` filters were
/// counting every seat's permanents).
#[test]
fn scourge_of_fleets_counts_only_your_islands() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::island());
    for _ in 0..3 {
        g.add_card_to_battlefield(1, catalog::island());
    }
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let sc = g.add_card_to_battlefield(0, catalog::scourge_of_fleets());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: sc }]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "toughness 2 > one Island");
}

/// Cabaretti Courtyard: "sacrifice it. When you do, search" — a land already
/// gone when the trigger resolves isn't sacrificed, so nothing is fetched.
#[test]
fn cabaretti_courtyard_searches_only_if_sacrificed() {
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::mountain());
    let cc = g.add_card_to_battlefield(0, catalog::cabaretti_courtyard());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: cc }]);
    let mut ev = Vec::new();
    g.destroy_permanent(cc, false, &mut ev);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 20);
    assert_eq!(g.players[0].library.len(), 1, "no search");
}

/// Heliod, Sun-Crowned: "target creature or enchantment you control" — Heliod
/// itself (a noncreature enchantment at low devotion) can take the counter.
#[test]
fn heliod_sun_crowned_can_target_itself() {
    let mut g = main_phase();
    let heliod = g.add_card_to_battlefield(0, catalog::heliod_sun_crowned());
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 1 }]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(heliod).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
}

/// Growing Rites of Itlimoc: "You MAY reveal a creature card" — declinable.
#[test]
fn growing_rites_of_itlimoc_pick_is_optional() {
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(None)]));
    let gr = g.add_card_to_battlefield(0, catalog::growing_rites_of_itlimoc());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: gr }]);
    drain_stack(&mut g);
    assert!(g.players[0].hand.is_empty());
}

/// Gitaxian Probe: "Look at target player's hand" — you may target yourself.
#[test]
fn gitaxian_probe_can_target_yourself() {
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::island());
    let gp = g.add_card_to_hand(0, catalog::gitaxian_probe());
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, gp, Some(Target::Player(0))).expect("self is a legal target");
}

/// CR 115.1 — "target opponent" printed over an implicit any-player slot
/// (`PlayerRef::Target(0)` with no declared filter) let the caster aim it at
/// themselves; `on_target_opponent` declares the slot (Bribery, Jeska's Will,
/// … — `scripts/audit_implicit_target_opponent.py`).
#[test]
fn cr_115_1_target_opponent_spells_cannot_target_their_caster() {
    let mut g = main_phase();
    let br = g.add_card_to_hand(0, catalog::bribery());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    assert!(cast(&mut g, br, Some(Target::Player(0))).is_err(), "not yourself");
    cast(&mut g, br, Some(Target::Player(1))).expect("an opponent");
}

// ── The rulings pass over pod seat ranks 1251-1450 ──────────────────────────

/// Embercleave: "{1} less for each ATTACKING creature you control" — creatures
/// that attacked earlier this turn don't discount it after combat.
#[test]
fn embercleave_counts_attacking_creatures_not_past_attacks() {
    let mut g = main_phase();
    g.step = TurnStep::PostCombatMain;
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].creatures_attacked_this_turn = 4;
    let ec = g.add_card_to_hand(0, catalog::embercleave());
    g.players[0].mana_pool.add(Color::Red, 2);
    assert!(cast(&mut g, ec, None).is_err(), "full {{4}}{{R}}{{R}} after combat");
}

/// Skirk Prospector: "Sacrifice a Goblin: Add {R}" — itself included
/// (2022-12-08 ruling).
#[test]
fn skirk_prospector_can_sacrifice_itself() {
    let mut g = main_phase();
    let sp = g.add_card_to_battlefield(0, catalog::skirk_prospector());
    activate(&mut g, sp, 0, None).expect("sacrifices itself");
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);
    assert!(g.battlefield_find(sp).is_none());
}

/// Xenagos, God of Revels: "+X/+X … where X is that creature's power".
#[test]
fn xenagos_god_of_revels_pumps_toughness_too() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::xenagos_god_of_revels());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4));
}

/// Fire Nation Palace (the TLA mono-land cycle): "enters tapped unless you
/// control a basic land" is a replacement (CR 614.12), not an ETB tap.
#[test]
fn fire_nation_palace_enters_tapped_as_a_replacement() {
    for (basic, tapped) in [(false, true), (true, false)] {
        let mut g = main_phase();
        if basic {
            g.add_card_to_battlefield(0, catalog::mountain());
        }
        let p = g.add_card_to_hand(0, catalog::fire_nation_palace());
        g.perform_action(GameAction::PlayLand(p)).expect("land drop");
        assert_eq!(g.battlefield_find(p).unwrap().tapped, tapped, "basic={basic}");
        assert!(g.stack.is_empty(), "no trigger");
    }
}

/// Springheart Nantuko: "If you didn't create a token this way, create a 1/1
/// Insect" — unattached, the Insect is free (2023 ruling).
#[test]
fn springheart_nantuko_unattached_makes_a_free_insect() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::springheart_nantuko());
    let land = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("land drop");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Insect").count(), 1);
}

// ── The rulings pass over pod seat ranks 1451-1650 ──────────────────────────

/// Thousand-Year Storm: "for each other instant and sorcery spell YOU'VE cast
/// before it this turn" — a creature spell and an opponent's spell don't count.
#[test]
fn thousand_year_storm_counts_your_instants_and_sorceries() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::thousand_year_storm());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(&mut g, bears, None).expect("Bears");
    drain_stack(&mut g);
    for _ in 0..2 {
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(Color::Red, 1);
        cast(&mut g, bolt, Some(Target::Player(1))).expect("Bolt");
        drain_stack(&mut g);
    }
    // First Bolt: 0 copies; second Bolt: 1 copy — three Bolts' worth.
    assert_eq!(g.players[1].life, 20 - 9);
}

/// Fumigate: "You gain 1 life for each creature destroyed this way" — an
/// indestructible creature isn't (2015-08-25 ruling).
#[test]
fn fumigate_counts_only_destroyed_creatures() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::darksteel_myr());
    let f = g.add_card_to_hand(0, catalog::fumigate());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);
    cast(&mut g, f, None).expect("Fumigate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 21);
}

/// Shriekmaw: "destroy target nonartifact, nonblack creature" — your own
/// creature is a legal target.
#[test]
fn shriekmaw_can_target_your_own_creature() {
    let mut g = main_phase();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let sm = g.add_card_to_hand(0, catalog::shriekmaw());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    cast(&mut g, sm, None).expect("Shriekmaw");
    drain_stack(&mut g);
    assert!(g.battlefield_find(mine).is_none(), "the only legal target");
}

/// Renata, Called to the Hunt: "Each other creature you control ENTERS with
/// an additional +1/+1 counter" — a token too, not only cast creatures.
#[test]
fn renata_counts_tokens_entering() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::renata_called_to_the_hunt());
    let raise = g.add_card_to_hand(0, catalog::raise_the_alarm());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, raise, None).expect("Raise the Alarm");
    drain_stack(&mut g);
    let soldiers: Vec<_> = g.battlefield.iter().filter(|c| c.is_token).collect();
    assert_eq!(soldiers.len(), 2);
    assert!(soldiers.iter().all(|c| c.counter_count(crabomination::card::CounterType::PlusOnePlusOne) == 1));
}

/// Throne of Geth: "Sacrifice an artifact" — itself included.
#[test]
fn throne_of_geth_can_sacrifice_itself() {
    let mut g = main_phase();
    let th = g.add_card_to_battlefield(0, catalog::throne_of_geth());
    activate(&mut g, th, 0, None).expect("sacrifices itself");
    drain_stack(&mut g);
    assert!(g.battlefield_find(th).is_none());
}

/// Talon Gates of Madara: "UP TO ONE target creature phases out".
#[test]
fn talon_gates_target_is_optional() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::DeclineTarget]));
    g.players[0].wants_ui = true;
    let tg = g.add_card_to_battlefield(0, catalog::talon_gates_of_madara());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: tg }]);
    if g.pending_decision.is_some() {
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::DeclineTarget)).expect("decline");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "declined: nothing phased out");
}

// ── The rulings pass over pod seat ranks 1651-1850 ──────────────────────────

/// "Sacrifice a [creature / artifact / Vampire …]" with no "another": the
/// source may pay with itself (Arcbound Ravager in response to removal). ~50
/// cards set `sac_other_may_be_source`; these need no mana and no target.
#[test]
fn sacrifice_an_x_costs_can_sacrifice_the_source() {
    for def in [
        catalog::arcbound_ravager(),
        catalog::fallen_angel(),
        catalog::bloodflow_connoisseur(),
        catalog::vampire_aristocrat(),
        catalog::ravenous_baloth(),
    ] {
        let name = def.name;
        let idx = def.activated_abilities.iter().position(|a| a.sac_other_filter.is_some()).expect(name);
        let mut g = main_phase();
        let id = g.add_card_to_battlefield(0, def);
        g.clear_sickness(id);
        activate(&mut g, id, idx, None).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        drain_stack(&mut g);
        assert!(g.battlefield_find(id).is_none(), "{name} sacrificed itself");
    }
}

/// Elvish Promenade: "a 1/1 Elf Warrior for each Elf you control" — a Kindred
/// Elf enchantment counts.
#[test]
fn elvish_promenade_counts_a_kindred_elf() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::prowess_of_the_fair());
    let ep = g.add_card_to_hand(0, catalog::elvish_promenade());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    cast(&mut g, ep, None).expect("Elvish Promenade");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 1);
}

/// Run Away Together: "Choose two target creatures controlled by different
/// players" — one target isn't enough.
#[test]
fn run_away_together_needs_two_targets() {
    let mut g = main_phase();
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let rat = g.add_card_to_hand(0, catalog::run_away_together());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(cast(&mut g, rat, Some(Target::Permanent(theirs))).is_err(), "a one-sided Unsummon");
}

/// Druid Class level 3: the land's P/T "are each equal to the number of lands
/// you control" — read live, not frozen at the level-up.
#[test]
fn druid_class_land_tracks_your_land_count() {
    let mut g = main_phase();
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    let dc = g.add_card_to_battlefield(0, catalog::druid_class());
    g.battlefield_find_mut(dc).unwrap().class_level = 3;
    g.dispatch_triggers_for_events(&[GameEvent::ClassLevelReached { source: dc, player: 0, level: 3 }]);
    drain_stack(&mut g);
    let animated = g.battlefield.iter().find(|c| g.computed_permanent(c.id).is_some_and(|cp| cp.card_types().contains(&crabomination::card::CardType::Creature))).map(|c| c.id);
    let animated = animated.expect("a land became a creature");
    let before = g.computed_permanent(animated).unwrap().power;
    g.add_card_to_battlefield(0, catalog::forest());
    assert_eq!(g.computed_permanent(animated).unwrap().power, before + 1, "live count");
    let _ = land;
}

// ── The rulings pass over pod seat ranks 1851-2050 ──────────────────────────

/// The verges: "{T}: Add {X}." unconditionally, the second color only with a
/// matching land. Bleachbone, Riverpyre and Wastewood had the two swapped.
#[test]
fn verges_tap_for_their_unconditional_color() {
    for (def, color) in [
        (catalog::bleachbone_verge(), Color::Black),
        (catalog::riverpyre_verge(), Color::Red),
        (catalog::wastewood_verge(), Color::Green),
    ] {
        let name = def.name;
        let mut g = main_phase();
        let land = g.add_card_to_battlefield(0, def);
        activate(&mut g, land, 0, None).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(g.players[0].mana_pool.amount(color), 1, "{name}");
        let mut g = main_phase();
        let land = g.add_card_to_battlefield(0, catalog::bleachbone_verge());
        assert!(activate(&mut g, land, 1, None).is_err(), "gated without a Plains/Swamp");
    }
}

/// Brave the Elements: "WHITE creatures you control gain protection".
#[test]
fn brave_the_elements_protects_only_white_creatures() {
    let mut g = main_phase();
    let white = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let green = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bte = g.add_card_to_hand(0, catalog::brave_the_elements());
    g.players[0].mana_pool.add(Color::White, 1);
    cast(&mut g, bte, None).expect("Brave the Elements");
    drain_stack(&mut g);
    let pro = |g: &GameState, id| {
        g.computed_permanent(id).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Protection(_)))
    };
    assert!(pro(&g, white), "white creature protected");
    assert!(!pro(&g, green), "green creature not");
}

/// Warden of the Grove: "endures X, where X is the number of counters on this
/// creature" — every kind of counter, not just +1/+1.
#[test]
fn warden_of_the_grove_counts_every_counter() {
    use crabomination::card::CounterType;
    let mut g = main_phase();
    let warden = g.add_card_to_battlefield(0, catalog::warden_of_the_grove());
    g.battlefield_find_mut(warden).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.battlefield_find_mut(warden).unwrap().add_counters(CounterType::Shield, 1);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: bear }]);
    drain_stack(&mut g);
    let on_bear = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne) as i32;
    let spirit = g.battlefield.iter().find(|c| c.is_token).map_or(0, |c| c.definition.power);
    assert_eq!(on_bear + spirit, 2, "endure 2");
}

/// Siege-Gang Commander: "Sacrifice a Goblin" — itself included.
#[test]
fn siege_gang_commander_can_sacrifice_itself() {
    let mut g = main_phase();
    let sg = g.add_card_to_battlefield(0, catalog::siege_gang_commander());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, sg, 0, Some(Target::Player(1))).expect("sacrifices itself");
    drain_stack(&mut g);
    assert!(g.battlefield_find(sg).is_none());
    assert_eq!(g.players[1].life, 18);
}

/// Archmage's Charm: "Target player draws two cards" — an opponent may be
/// the one who draws.
#[test]
fn archmages_charm_draw_mode_targets_a_player() {
    let mut g = main_phase();
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::island());
    }
    let ac = g.add_card_to_hand(0, catalog::archmages_charm());
    g.players[0].mana_pool.add(Color::Blue, 3);
    let h1 = g.players[1].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: ac,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: Some(1),
        x_value: None,
    })
    .expect("draw mode on an opponent");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), h1 + 2);
}

/// Flare of Duplication: "Copy target INSTANT OR SORCERY spell".
#[test]
fn flare_of_duplication_cannot_copy_a_creature_spell() {
    let mut g = main_phase();
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    cast(&mut g, bears, None).expect("bears on the stack");
    g.priority.player_with_priority = 0;
    let flare = g.add_card_to_hand(0, catalog::flare_of_duplication());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);
    assert!(cast(&mut g, flare, Some(Target::Permanent(bears))).is_err(), "not a creature spell");
}

/// Another Round: "Exile ANY NUMBER of creatures you control" — a token you'd
/// lose isn't forced through the blink (the bot's default skips it).
#[test]
fn another_round_spares_tokens_by_default() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let ar = g.add_card_to_hand(0, catalog::another_round());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    let tok = g.resolve_effect(
        &Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::ONE,
            definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
        },
        &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0),
    );
    tok.expect("a token");
    let token = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    g.perform_action(GameAction::CastSpell { card_id: ar, target: None, additional_targets: vec![], mode: None, x_value: Some(0) })
        .expect("Another Round, X = 0");
    drain_stack(&mut g);
    assert!(g.battlefield_find(token).is_some(), "the token stays");
    let bear = g.battlefield.iter().find(|c| c.definition.name == "Grizzly Bears").expect("back");
    assert!(bear.summoning_sick, "the bear blinked");
}

/// Kambal, Profiteering Mayor: "Whenever one or more tokens your opponents
/// control enter, FOR EACH OF THEM, create a tapped token that's a copy of it."
#[test]
fn kambal_copies_each_token_of_the_batch() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::kambal_profiteering_mayor());
    let evs = g
        .resolve_effect(
            &Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::Const(3),
                definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
            },
            &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0),
        )
        .expect("three Treasures");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let mine = g.battlefield.iter().filter(|c| c.is_token && c.controller == 0).count();
    assert_eq!(mine, 3, "one copy per token");
}

/// Blade of the Bloodchief: the Equipment's own trigger (CR 603.3a) — the
/// counters land on the equipped creature.
#[test]
fn blade_of_the_bloodchief_grows_the_equipped_creature() {
    use crabomination::card::CounterType;
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blade = g.add_card_to_battlefield(0, catalog::blade_of_the_bloodchief());
    g.battlefield_find_mut(blade).unwrap().attached_to = Some(bear);
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[GameEvent::CreatureDied { card_id: victim }]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.battlefield_find(blade).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// CR 115.1 — the rest of the "target opponent" spells over an implicit
/// any-player slot (`audit_implicit_target_opponent.py`: 134 → 25).
#[test]
fn cr_115_1_more_target_opponent_spells_cannot_target_their_caster() {
    for def in [catalog::mind_funeral(), catalog::head_games(), catalog::lifes_finale(), catalog::intimidation_tactics()] {
        let name = def.name;
        let mut g = main_phase();
        let id = g.add_card_to_hand(0, def);
        for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
            g.players[0].mana_pool.add(c, 3);
        }
        assert!(cast(&mut g, id, Some(Target::Player(0))).is_err(), "{name}: not yourself");
        cast(&mut g, id, Some(Target::Player(1))).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

// ── The rulings pass over pod seat ranks 2051-2250 ──────────────────────────

/// Mirror Image: "enter as a copy of a creature you control" — no "except it
/// isn't legendary", so a copied legend meets the legend rule (CR 704.5j).
#[test]
fn mirror_image_copies_a_legend_as_a_legend() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::ruby_daring_tracker());
    let mi = g.add_card_to_hand(0, catalog::mirror_image());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    cast(&mut g, mi, None).expect("Mirror Image");
    drain_stack(&mut g);
    let rubies = g.battlefield.iter().filter(|c| c.definition.name == "Ruby, Daring Tracker" || c.id == mi).count();
    assert_eq!(rubies, 1, "the legend rule kept one");
}

/// Mikaeus, the Unhallowed: "Whenever a Human deals damage to you, destroy it"
/// — your own Human included (2018-12-07 ruling).
#[test]
fn mikaeus_destroys_your_own_human() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::mikaeus_the_unhallowed());
    let human = g.add_card_to_battlefield(0, catalog::thalia_guardian_of_thraben());
    g.dispatch_triggers_for_events(&[GameEvent::DamageDealt {
        amount: 1,
        to_player: Some(0),
        to_card: None,
        combat: true,
        from_controller: Some(0),
        from_card: Some(human),
    }]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(human).is_none(), "destroyed");
}

/// Perpetual Timepiece: with no targets it still shuffles (2016-09-20 ruling).
#[test]
fn perpetual_timepiece_shuffles_with_no_targets() {
    let mut g = main_phase();
    for _ in 0..30 {
        g.add_card_to_library(0, catalog::island());
    }
    g.add_card_to_library(0, catalog::grizzly_bears());
    let pt = g.add_card_to_battlefield(0, catalog::perpetual_timepiece());
    g.players[0].mana_pool.add_colorless(2);
    let before: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    activate(&mut g, pt, 1, None).expect("no targets");
    drain_stack(&mut g);
    let after: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    assert_ne!(before, after, "shuffled");
}

// ── The rulings pass over pod seat ranks 2251-2450 ──────────────────────────

/// "Counter target spell. … where X is that spell's mana value" reads the
/// target even when it can't be countered (Spell Swindle / Access Denied
/// rulings) — `CounterSpell` records it before the uncounterable skip.
#[test]
fn access_denied_counts_an_uncounterable_targets_mana_value() {
    let mut g = main_phase();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    cast(&mut g, bears, None).expect("bears on the stack");
    for si in g.stack.iter_mut() {
        if let crabomination::game::types::StackItem::Spell { uncounterable, .. } = si {
            *uncounterable = true;
        }
    }
    g.priority.player_with_priority = 0;
    let ad = g.add_card_to_hand(0, catalog::access_denied());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    cast(&mut g, ad, Some(Target::Permanent(bears))).expect("Access Denied");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.controller == 0).count(), 2, "two Thopters");
    assert!(g.battlefield.iter().any(|c| c.id == bears), "the Bears resolved anyway");
}

/// Temur Ascendancy: "Creatures you control have haste" — not just the big ones.
#[test]
fn temur_ascendancy_hastes_every_creature() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::temur_ascendancy());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Haste));
}

/// Decree of Pain: "Draw a card for each creature destroyed this way" — an
/// indestructible survivor doesn't count.
#[test]
fn decree_of_pain_draws_for_creatures_actually_destroyed() {
    let mut g = main_phase();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
    }
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::darksteel_myr());
    let dp = g.add_card_to_hand(0, catalog::decree_of_pain());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(6);
    let hand = g.players[0].hand.len();
    cast(&mut g, dp, None).expect("Decree of Pain");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand - 1 + 2, "two destroyed, Myr survives");
}

// ── The rulings pass over pod seat ranks 2451-2650 ──────────────────────────

/// Azami, Lady of Scrolls: "Tap an untapped Wizard you control" — a lone,
/// summoning-sick Azami taps herself (not a {T} cost).
#[test]
fn azami_taps_herself_to_draw() {
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::island());
    let azami = g.add_card_to_battlefield(0, catalog::azami_lady_of_scrolls());
    let hand = g.players[0].hand.len();
    activate(&mut g, azami, 0, None).expect("taps herself");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1);
    assert!(g.battlefield_find(azami).unwrap().tapped);
}

/// Time Sieve: "{T}, Sacrifice five artifacts" — it may be one of the five.
#[test]
fn time_sieve_counts_itself_among_the_five() {
    let mut g = main_phase();
    let ts = g.add_card_to_battlefield(0, catalog::time_sieve());
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::ornithopter());
    }
    activate(&mut g, ts, 0, None).expect("four others + itself");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ts).is_none());
}

// ── The rulings pass over pod seat ranks 2651-3050 ──────────────────────────

/// Field of the Dead: "This land enters tapped" — the land, not its Zombies.
#[test]
fn field_of_the_dead_enters_tapped_and_its_zombies_do_not() {
    let mut g = main_phase();
    for land in [catalog::plains(), catalog::island(), catalog::swamp(), catalog::mountain(), catalog::forest(), catalog::seat_of_the_synod()] {
        g.add_card_to_battlefield(0, land);
    }
    let field = g.add_card_to_hand(0, catalog::field_of_the_dead());
    g.perform_action(GameAction::PlayLand(field)).expect("play Field");
    drain_stack(&mut g);
    assert!(g.battlefield_find(field).unwrap().tapped, "the land enters tapped");
    let zombie = g.battlefield.iter().find(|c| c.definition.name == "Zombie").expect("seven names → a Zombie");
    assert!(!zombie.tapped, "the token doesn't");
}

/// Repercussion: "Whenever a creature is dealt damage" — a planeswalker isn't.
#[test]
fn repercussion_ignores_damage_to_planeswalkers() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::repercussion());
    let jace = g.add_card_to_battlefield(1, catalog::jace_beleren());
    let shock = g.add_card_to_hand(0, catalog::shock());
    g.players[0].mana_pool.add(Color::Red, 1);
    let life = g.players[1].life;
    cast(&mut g, shock, Some(Target::Permanent(jace))).expect("Shock the walker");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life, "no echo onto the walker's controller");
}

/// Sojourner's Companion: "Artifact landcycling {2}" — an artifact land, not a Plains.
#[test]
fn sojourners_companion_cycles_for_an_artifact_land() {
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::plains());
    let seat = g.add_card_to_library(0, catalog::seat_of_the_synod());
    let sc = g.add_card_to_hand(0, catalog::sojourners_companion());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Landcycle { card_id: sc }).expect("artifact landcycling");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == seat), "fetched Seat of the Synod");
}

/// Unctus, Grand Metatect: "Until end of turn, target creature you control
/// becomes a blue artifact in addition to its other colors and types."
#[test]
fn unctus_makes_a_blue_artifact_until_end_of_turn() {
    let mut g = main_phase();
    let unctus = g.add_card_to_battlefield(0, catalog::unctus_grand_metatect());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Blue, 1);
    activate(&mut g, unctus, 0, Some(Target::Permanent(bear))).expect("{U/P}");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert!(cp.card_types().contains(&crabomination::card::CardType::Artifact));
    assert!(cp.colors.contains(Color::Blue) && cp.colors.contains(Color::Green));
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass to the next turn");
    }
    assert!(!g.computed_permanent(bear).unwrap().card_types().contains(&crabomination::card::CardType::Artifact), "until end of turn");
}

/// Kozilek, Butcher of Truth: "its owner shuffles their graveyard into their
/// library" — a thief's graveyard is untouched.
#[test]
fn kozilek_shuffles_its_owners_graveyard() {
    let mut g = main_phase();
    let koz = g.add_card_to_battlefield(1, catalog::kozilek_butcher_of_truth());
    g.battlefield_find_mut(koz).unwrap().controller = 0;
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let murder = g.add_card_to_hand(0, catalog::murder());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, murder, Some(Target::Permanent(koz))).expect("Murder");
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.is_empty(), "the owner's graveyard (with Kozilek) shuffled in");
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Grizzly Bears"), "the thief's stays");
}

/// Burgeoning: "put a land card from your hand onto the battlefield" — not
/// from the graveyard.
#[test]
fn burgeoning_puts_lands_from_hand_only() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::burgeoning());
    let gy_land = g.add_card_to_graveyard(0, catalog::forest());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let opp_land = g.add_card_to_hand(1, catalog::island());
    g.perform_action(GameAction::PlayLand(opp_land)).expect("opponent's land drop");
    drain_stack(&mut g);
    assert!(g.battlefield_find(gy_land).is_none(), "the graveyard Forest stays put");
}

/// Harsh Mentor: "an ability of an artifact, creature, or land" — a loyalty
/// ability is a planeswalker's.
#[test]
fn harsh_mentor_ignores_loyalty_abilities() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::harsh_mentor());
    let lili = g.add_card_to_battlefield(1, catalog::liliana_of_the_veil());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: lili, ability_index: 0, target: None, x_value: None })
        .expect("Liliana +1");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life);
}

// ── The rulings pass over pod seat ranks 3051-3450 ──────────────────────────

/// Roxanne, Starfall Savant: "Whenever you tap an artifact token for mana, add
/// one mana of any type that artifact token produced" (the clause was missing).
#[test]
fn roxanne_doubles_artifact_token_mana() {
    let mut g = main_phase();
    let rox = g.add_card_to_battlefield(0, catalog::roxanne_starfall_savant());
    let etb = catalog::roxanne_starfall_savant().triggered_abilities[0].effect.clone();
    g.resolve_effect(&etb, &crabomination::game::effects::EffectContext::for_ability(rox, 0, None)).unwrap();
    drain_stack(&mut g);
    let meteorite = g.battlefield.iter().find(|c| c.definition.name == "Meteorite").expect("Meteorite").id;
    g.battlefield_find_mut(meteorite).unwrap().tapped = false;
    activate(&mut g, meteorite, 0, None).expect("tap the Meteorite");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 2);
}

/// Oni-Cult Anvil: "{T}, Sacrifice an artifact" — it may sacrifice itself.
#[test]
fn oni_cult_anvil_sacrifices_itself() {
    let mut g = main_phase();
    let anvil = g.add_card_to_battlefield(0, catalog::oni_cult_anvil());
    let life = g.players[1].life;
    activate(&mut g, anvil, 0, None).expect("tap and sacrifice itself");
    drain_stack(&mut g);
    assert!(g.battlefield_find(anvil).is_none());
    assert_eq!(g.players[1].life, life - 1);
}

/// Priest of Fell Rites' unearth: "Exile it … if it would leave the battlefield".
#[test]
fn priest_of_fell_rites_unearthed_is_exiled_when_it_dies() {
    let mut g = main_phase();
    let priest = g.add_card_to_graveyard(0, catalog::priest_of_fell_rites());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    activate(&mut g, priest, 1, None).expect("unearth");
    drain_stack(&mut g);
    assert!(g.battlefield_find(priest).is_some());
    let murder = g.add_card_to_hand(0, catalog::murder());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, murder, Some(Target::Permanent(priest))).expect("Murder");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == priest), "exiled, not in the graveyard");
}

/// Eldrazi Temple's {C}{C} funds only **colorless** Eldrazi spells, and the
/// abilities of colorless Eldrazi (it used to fund any Eldrazi spell and no
/// ability).
#[test]
fn eldrazi_temple_funds_colorless_eldrazi_spells_and_abilities() {
    use crabomination::mana::SpendRestriction;
    let r = SpendRestriction::ColorlessTypeSpellOrItsAbility(crabomination::card::CreatureType::Eldrazi);
    assert!(r.allows(&catalog::thought_knot_seer().spell_kind()), "a colorless Eldrazi spell");
    assert!(r.allows(&catalog::eldrazi_displacer().ability_spend_kind()), "a colorless Eldrazi's ability");
    let mut colored = catalog::thought_knot_seer();
    colored.color_override = Some(vec![Color::Green]);
    assert!(!r.allows(&colored.spell_kind()), "a green Eldrazi");
    assert!(!r.allows(&catalog::grizzly_bears().spell_kind()));
    assert!(!r.allows(&catalog::grizzly_bears().ability_spend_kind()));
}

/// CR 702.142a — under Birgi a creature you control can boast twice during
/// your turn (a third is refused); without Birgi, once.
#[test]
fn cr_702_142a_birgi_lets_creatures_boast_twice() {
    for birgi in [false, true] {
        let mut g = main_phase();
        if birgi {
            g.add_card_to_battlefield(0, catalog::birgi_god_of_storytelling());
        }
        let usher = g.add_card_to_battlefield(0, catalog::usher_of_the_fallen());
        g.battlefield.find_by_id_mut(usher).unwrap().attacked_this_turn = true;
        g.players[0].mana_pool.add(Color::White, 10);
        let mut ok = 0;
        for _ in 0..3 {
            if activate(&mut g, usher, 0, None).is_ok() {
                drain_stack(&mut g);
                ok += 1;
            }
        }
        assert_eq!(ok, if birgi { 2 } else { 1 }, "birgi={birgi}");
    }
}

/// CR 602.1 — "{cost}: Enchanted creature …" on an Aura is the Aura's own
/// ability: on an opponent's creature, the Aura's controller activates it and
/// nothing is granted to the host (Freed from the Real's class).
#[test]
fn cr_602_1_aura_abilities_are_the_auras_controllers() {
    let regen = |c: &crabomination::card::CardInstance| c.regeneration_shields == 1;
    for (def, pumps) in [
        (catalog::firebreathing(), true),
        (catalog::fiery_mantle(), true),
        (catalog::shivs_embrace(), true),
        (catalog::shadow_lance(), true),
        (catalog::regeneration(), false),
        (catalog::gaeas_embrace(), false),
        (catalog::jolraels_favor(), false),
    ] {
        let name = def.name;
        let mut g = main_phase();
        let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let aura = g.add_card_to_hand(0, def);
        for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
            g.players[0].mana_pool.add(c, 5);
        }
        g.perform_action(GameAction::CastSpell { card_id: aura, target: Some(Target::Permanent(foe)), additional_targets: vec![], mode: None, x_value: None })
            .expect(name);
        drain_stack(&mut g);
        assert!(g.granted_abilities_for(foe).is_empty(), "{name}: nothing granted");
        let before = g.computed_permanent(foe).unwrap().power;
        activate(&mut g, aura, 0, None).expect(name);
        drain_stack(&mut g);
        let host = g.battlefield_find(foe).unwrap();
        if pumps {
            assert!(g.computed_permanent(foe).unwrap().power > before, "{name} pumped");
        } else {
            assert!(regen(host), "{name} shielded");
        }
    }
}

/// Obsidian Battle-Axe: "Whenever a Warrior creature enters, you may attach
/// this Equipment to it" — any player's Warrior triggers it; the bot declines
/// arming another seat's and takes its own.
#[test]
fn obsidian_battle_axe_triggers_on_any_warrior() {
    use crabomination::server::bot::optional_trigger_beneficial;
    const ASK: &str = "Attach Obsidian Battle-Axe to it?";
    let mut g = main_phase();
    let axe = g.add_card_to_battlefield(0, catalog::obsidian_battle_axe());
    g.players[0].wants_ui = true;
    for (seat, expect) in [(1, false), (0, true)] {
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        let warrior = g.add_card_to_hand(seat, catalog::kargan_intimidator());
        g.players[seat].mana_pool.add(Color::Red, 2);
        g.perform_action(GameAction::CastSpell {
            card_id: warrior,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast the Warrior");
        for _ in 0..8 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        assert!(g.pending_decision.is_some(), "seat {seat}'s Warrior asks the Axe's controller");
        assert_eq!(optional_trigger_beneficial(&g, axe, ASK), expect, "seat {seat}");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(expect))).expect("answer");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(axe).and_then(|c| c.attached_to), expect.then_some(warrior));
    }
}

// ── Rulings pass over pod seat ranks 3451-3650 (2026-12-05) ────────────────

fn resolve_trigger(g: &mut GameState, source: CardId, effect: &Effect) {
    let events = g
        .resolve_effect(effect, &crabomination::game::effects::EffectContext::for_ability(source, 0, None))
        .expect("resolves");
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

/// Clive, Ifrit's Dominant: "you may discard your hand, then draw cards equal
/// to your devotion to red" — not the old hand size plus the devotion.
#[test]
fn clive_draws_its_devotion_not_its_hand() {
    let mut g = main_phase();
    let clive = g.add_card_to_hand(0, catalog::clive_ifrits_dominant());
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::grizzly_bears());
    }
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    g.players[0].mana_pool.add(Color::Red, 6);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::CastSpell { card_id: clive, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Clive");
    drain_stack(&mut g);
    // Devotion to red: Clive's own {R}{R}. (The discard is the hand's size: a
    // `Const(100)` discard read as an unpayable may-cost and was never offered.)
    assert_eq!(g.players[0].graveyard.len(), 3, "the hand is discarded");
    assert_eq!(g.players[0].hand.len(), 2);
}

/// Crawling Infestation: "creature cards are put into your graveyard from
/// anywhere during your turn" — not on an opponent's turn.
#[test]
fn crawling_infestation_only_on_your_turn() {
    for (active, insects) in [(1usize, 0usize), (0, 1)] {
        let mut g = main_phase();
        g.active_player_idx = active;
        g.add_card_to_battlefield(0, catalog::crawling_infestation());
        let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let destroy = Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
        let ctx = crabomination::game::effects::EffectContext::for_ability(bears, 0, Some(Target::Permanent(bears)));
        let events = g.resolve_effect(&destroy, &ctx).expect("destroy");
        g.dispatch_triggers_for_events(&events);
        drain_stack(&mut g);
        let n = g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Insect").count();
        assert_eq!(n, insects, "active seat {active}");
    }
}

/// Call of the Ring: "you may pay 2 life" (CR 119.4) — at 1 life there is no
/// life to pay and no draw.
#[test]
fn call_of_the_ring_cant_pay_life_it_lacks() {
    let mut g = main_phase();
    let ring = g.add_card_to_battlefield(0, catalog::call_of_the_ring());
    g.add_card_to_library(0, catalog::island());
    g.players[0].life = 1;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let pay = catalog::call_of_the_ring().triggered_abilities[1].effect.clone();
    resolve_trigger(&mut g, ring, &pay);
    assert_eq!((g.players[0].life, g.players[0].hand.len()), (1, 0));
}

/// Silundi Vision: "look at the top six … put the rest on the bottom" — the
/// cards under the instant don't stay on top.
#[test]
fn silundi_vision_bottoms_all_six() {
    let mut g = main_phase();
    g.players[0].library.clear();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::island());
    }
    let sv = g.add_card_to_hand(0, catalog::silundi_vision());
    g.players[0].mana_pool.add(Color::Blue, 3);
    g.perform_action(GameAction::CastSpell { card_id: sv, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt));
    assert_eq!(g.players[0].library[0].definition.name, "Island");
}

// ── Rulings pass over pod seat ranks 3651-3850 (2026-12-05) ────────────────

/// Yorion, Sky Nomad: "exile any number of other nonland permanents you own
/// and control" — a stolen permanent stays.
#[test]
fn yorion_leaves_a_stolen_permanent_alone() {
    let mut g = main_phase();
    let yorion = g.add_card_to_battlefield(0, catalog::yorion_sky_nomad());
    let mine = g.add_card_to_battlefield(0, catalog::sol_ring());
    let stolen = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    let etb = catalog::yorion_sky_nomad().triggered_abilities[0].effect.clone();
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Cards(vec![mine, stolen]),
    ]));
    resolve_trigger(&mut g, yorion, &etb);
    assert!(g.battlefield_find(mine).is_none(), "your own Sol Ring is exiled");
    assert_eq!(g.battlefield_find(stolen).map(|c| c.controller), Some(0), "the stolen one stays yours");
}

/// Crossway Troublemakers: "you may pay 2 life" (CR 119.4) — not at 1 life.
#[test]
fn crossway_troublemakers_pays_life_it_has() {
    let mut g = main_phase();
    let ct = g.add_card_to_battlefield(0, catalog::crossway_troublemakers());
    g.add_card_to_library(0, catalog::island());
    g.players[0].life = 1;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let pay = catalog::crossway_troublemakers().triggered_abilities.last().unwrap().effect.clone();
    resolve_trigger(&mut g, ct, &pay);
    assert_eq!((g.players[0].life, g.players[0].hand.len()), (1, 0));
}

// ── Rulings pass over pod seat ranks 3851-4250 (2026-12-05) ────────────────

/// City of Traitors: "When you play another land" — a land put onto the
/// battlefield doesn't trigger it (2004-10-04 ruling); playing one does.
#[test]
fn city_of_traitors_sacrifices_only_to_a_land_play() {
    let mut g = main_phase();
    let city = g.add_card_to_battlefield(0, catalog::city_of_traitors());
    let put = g.add_card_to_battlefield(0, catalog::forest());
    g.dispatch_triggers_for_events(&[GameEvent::LandPlayed { player: 0, card_id: put, played: false, from_hand: false }]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(city).is_some(), "a ramped land is not a land play");
    let land = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("land drop");
    drain_stack(&mut g);
    assert!(g.battlefield_find(city).is_none(), "the land play sacrifices it");
    assert!(g.battlefield_find(put).is_some() && g.battlefield_find(land).is_some(), "itself, not another land");
}

/// Horn of Greed: "Whenever a player plays a land" — not a land put onto the
/// battlefield (the "plays a land" class: CR 305.1).
#[test]
fn horn_of_greed_draws_only_for_a_land_play() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::horn_of_greed());
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::island());
    }
    let put = g.add_card_to_battlefield(1, catalog::forest());
    let hand = g.players[1].hand.len();
    g.dispatch_triggers_for_events(&[GameEvent::LandPlayed { player: 1, card_id: put, played: false, from_hand: false }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand);
    g.dispatch_triggers_for_events(&[GameEvent::LandPlayed { player: 1, card_id: put, played: true, from_hand: true }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand + 1);
}

/// Bladehold War-Whip: "Equip abilities you activate of *other* Equipment
/// cost {1} less" — its own equip {3}{R}{W} is paid in full.
#[test]
fn bladehold_war_whip_discounts_only_other_equipment() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let whip = g.add_card_to_battlefield(0, catalog::bladehold_war_whip());
    let saw = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.perform_action(GameAction::Equip { equipment: saw, target: bear }).expect("Bonesplitter's {1} is free");
    drain_stack(&mut g);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    assert!(g.perform_action(GameAction::Equip { equipment: whip, target: bear }).is_err(), "{{2}}{{R}}{{W}} is short");
}

/// Bladegraft Aspirant: "Activated abilities of Equipment you control that
/// target this creature cost {1} less" — not an equip onto another creature.
#[test]
fn bladegraft_aspirant_discounts_equips_onto_itself() {
    let mut g = main_phase();
    let asp = g.add_card_to_battlefield(0, catalog::bladegraft_aspirant());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let saw = g.add_card_to_battlefield(0, catalog::bonesplitter());
    assert!(g.perform_action(GameAction::Equip { equipment: saw, target: bear }).is_err());
    g.perform_action(GameAction::Equip { equipment: saw, target: asp }).expect("free onto the Aspirant");
    drain_stack(&mut g);
}

/// Daybreak Coronet: "Enchant creature with another Aura attached to it" —
/// once the other Aura leaves, the Coronet is put into the graveyard
/// (2007-05-01 ruling, CR 704.5m).
#[test]
fn daybreak_coronet_falls_off_without_another_aura() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::pacifism());
    g.battlefield_find_mut(other).unwrap().attached_to = Some(bear);
    let crown = g.add_card_to_battlefield(0, catalog::daybreak_coronet());
    g.battlefield_find_mut(crown).unwrap().attached_to = Some(bear);
    g.check_state_based_actions();
    assert!(g.battlefield_find(crown).is_some(), "legal beside Pacifism");
    g.battlefield_find_mut(other).unwrap().attached_to = None;
    g.check_state_based_actions();
    assert!(g.battlefield_find(crown).is_none(), "its own attachment doesn't count");
}

/// Empyrial Plate: "+1/+1 for each card in *your* hand" — the Plate
/// controller's hand, even on a creature another player controls.
#[test]
fn empyrial_plate_counts_its_controllers_hand() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let plate = g.add_card_to_battlefield(0, catalog::empyrial_plate());
    g.battlefield_find_mut(plate).unwrap().attached_to = Some(bear);
    g.players[1].hand.clear();
    g.players[0].hand.clear();
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::island());
    }
    assert_eq!(g.computed_permanent(bear).unwrap().power, 5);
}

/// Starfall Invocation: "return a creature card put into your graveyard this
/// way" — chosen as it resolves among the destroyed (ruling), not a creature
/// card already in the graveyard.
#[test]
fn starfall_invocation_returns_a_creature_it_destroyed() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let old = g.add_card_to_graveyard(0, catalog::hill_giant());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let src = g.add_card_to_hand(0, catalog::starfall_invocation());
    let gifted = catalog::starfall_invocation().gift.unwrap().gifted_effect;
    resolve_trigger(&mut g, src, &gifted);
    assert!(g.battlefield_find(bear).is_some(), "the destroyed bear returns");
    assert!(g.battlefield_find(theirs).is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == old), "the older card stays");
}

/// Skullwinder: "That player returns a card from their graveyard to their
/// hand" — mandatory; an empty pick still returns one.
#[test]
fn skullwinder_opponent_must_return_a_card() {
    let mut g = main_phase();
    let sw = g.add_card_to_battlefield(0, catalog::skullwinder());
    let card = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![])]));
    let etb = catalog::skullwinder().triggered_abilities[0].effect.clone();
    resolve_trigger(&mut g, sw, &etb);
    assert!(g.players[1].hand.iter().any(|c| c.id == card));
}

/// Ajani's Chosen: "If that enchantment is an Aura, you may attach it to the
/// token" — your Aura on an opponent's creature may move too.
#[test]
fn ajanis_chosen_moves_an_aura_off_an_opponents_creature() {
    let mut g = main_phase();
    let ac = g.add_card_to_battlefield(0, catalog::ajanis_chosen());
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let pac = g.add_card_to_battlefield(0, catalog::pacifism());
    g.battlefield_find_mut(pac).unwrap().attached_to = Some(foe);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let trig = catalog::ajanis_chosen().triggered_abilities[0].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(ac, 0, None);
    ctx.trigger_source = Some(crabomination::game::effects::EntityRef::Permanent(pac));
    let events = g.resolve_effect(&trig, &ctx).expect("resolves");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    let host = g.battlefield_find(pac).and_then(|c| c.attached_to);
    assert!(host.is_some_and(|h| h != foe), "Pacifism moved to the Cat");
}

/// Lich-Knights' Conquest (CR 701.21a): the caster chooses *which*
/// artifacts, enchantments and tokens to sacrifice.
#[test]
fn lich_knights_conquest_sacrifices_the_chosen_permanents() {
    let mut g = main_phase();
    let keep = g.add_card_to_battlefield(0, catalog::sol_ring());
    let give = g.add_card_to_battlefield(0, catalog::mind_stone());
    let dead = g.add_card_to_graveyard(0, catalog::serra_angel());
    let lkc = g.add_card_to_hand(0, catalog::lich_knights_conquest());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![give])]));
    g.perform_action(GameAction::CastSpell { card_id: lkc, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(keep).is_some() && g.battlefield_find(give).is_none());
    assert!(g.battlefield_find(dead).is_some(), "one sacrifice, one creature back");
}

// ── Rulings pass over pod seat ranks 4251-4650 (2026-12-05) ────────────────

/// Tyvar, the Pummeler: "Tap another untapped creature you control: Tyvar
/// gains indestructible until end of turn. Tap it." — not itself, and Tyvar taps.
#[test]
fn tyvar_taps_another_creature_and_itself() {
    let mut g = main_phase();
    let tyvar = g.add_card_to_battlefield(0, catalog::tyvar_the_pummeler());
    g.clear_sickness(tyvar);
    assert!(activate(&mut g, tyvar, 0, None).is_err(), "Tyvar can't tap itself to pay");
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    activate(&mut g, tyvar, 0, None).expect("tap the bear");
    drain_stack(&mut g);
    let t = g.battlefield_find(tyvar).unwrap();
    assert!(t.tapped && g.battlefield_find(bear).unwrap().tapped);
    assert!(g.computed_permanent(tyvar).unwrap().keywords().contains(&Keyword::Indestructible));
}

/// Bonecrusher Giant: "Whenever this creature becomes the target of a spell,
/// this creature deals 2 damage to that spell's controller" — not on an
/// ability, and never to the Giant's own controller (it once was).
#[test]
fn bonecrusher_giant_ignores_ability_targets() {
    let mut g = main_phase();
    let giant = g.add_card_to_battlefield(1, catalog::bonecrusher_giant());
    let pyro = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.clear_sickness(pyro);
    let life = g.players[0].life;
    activate(&mut g, pyro, 0, Some(Target::Permanent(giant))).expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "an ability isn't a spell");
    let shock = g.add_card_to_hand(0, catalog::shock());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: shock, target: Some(Target::Permanent(giant)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Shock");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 2, "a spell is, and its caster takes the 2");
    assert_eq!(g.players[1].life, 20, "never the Giant's controller");
}

/// Ruthless Knave: "Sacrifice a creature" — the Knave itself qualifies.
#[test]
fn ruthless_knave_may_sacrifice_itself() {
    let mut g = main_phase();
    let knave = g.add_card_to_battlefield(0, catalog::ruthless_knave());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    activate(&mut g, knave, 0, None).expect("the Knave pays its own cost");
    drain_stack(&mut g);
    assert!(g.battlefield_find(knave).is_none());
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Treasure").count(), 2);
}

/// Ascendant Packleader: "enters with a +1/+1 counter … if you control a
/// permanent with mana value 4 or greater" — a replacement (CR 614.1c), no
/// trigger to respond to.
#[test]
fn ascendant_packleader_enters_with_its_counter() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::serra_angel());
    let wolf = g.add_card_to_hand(0, catalog::ascendant_packleader());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell { card_id: wolf, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.stack.is_empty(), "no enters trigger");
    assert_eq!(g.battlefield_find(wolf).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
}

/// Naga Fleshcrafter: "enter as a copy of any creature on the battlefield" —
/// an opponent's too.
#[test]
fn naga_fleshcrafter_copies_an_opponents_creature() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let naga = g.add_card_to_hand(0, catalog::naga_fleshcrafter());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell { card_id: naga, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(naga).unwrap().definition.name, "Serra Angel");
}

/// Lair of the Hydra: "If you control two or more other lands, this land
/// enters tapped" — not the fastland's three.
#[test]
fn lair_of_the_hydra_enters_tapped_beside_two_lands() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    let lair = g.add_card_to_hand(0, catalog::lair_of_the_hydra());
    g.perform_action(GameAction::PlayLand(lair)).expect("land drop");
    drain_stack(&mut g);
    assert!(g.battlefield_find(lair).unwrap().tapped);
}

/// Stoneforge Mystic: "You may put an Equipment card from your hand onto the
/// battlefield" — the player picks which (it took the first in hand).
#[test]
fn stoneforge_mystic_puts_the_chosen_equipment() {
    let mut g = main_phase();
    let sfm = g.add_card_to_battlefield(0, catalog::stoneforge_mystic());
    g.clear_sickness(sfm);
    g.players[0].hand.clear();
    let first = g.add_card_to_hand(0, catalog::bonesplitter());
    let chosen = g.add_card_to_hand(0, catalog::empyrial_plate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![chosen])]));
    activate(&mut g, sfm, 0, None).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(chosen).is_some() && g.battlefield_find(first).is_none());
}

/// Chevill, Bane of Monsters: "a permanent an opponent controls with a
/// bounty counter on it dies" — not one of yours.
#[test]
fn chevill_hears_only_opponents_bounties() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::chevill_bane_of_monsters());
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for id in [mine, theirs] {
        g.battlefield_find_mut(id).unwrap().add_counters(crabomination::card::CounterType::Bounty, 1);
    }
    let life = g.players[0].life;
    let bears = crabomination::card::SelectionRequirement::HasName("Grizzly Bears".into());
    let wrath = Effect::Destroy { what: crabomination::effect::Selector::EachPermanent(bears) };
    let ev = g.resolve_effect(&wrath, &crabomination::game::effects::EffectContext::for_ability(theirs, 1, None)).expect("wrath");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 3, "one trigger, for the opponent's bounty");
}

// ── Rulings pass over pod seat ranks 4651-5050 (2026-12-05) ────────────────

/// Saffi Eriksdotter: "When target creature is put into *your* graveyard this
/// turn, return that card" — an opponent's creature stays dead.
#[test]
fn saffi_returns_only_a_card_put_into_your_graveyard() {
    for (owner, back) in [(0, true), (1, false)] {
        let mut g = main_phase();
        let saffi = g.add_card_to_battlefield(0, catalog::saffi_eriksdotter());
        let bear = g.add_card_to_battlefield(owner, catalog::grizzly_bears());
        activate(&mut g, saffi, 0, Some(Target::Permanent(bear))).expect("sacrifice Saffi");
        drain_stack(&mut g);
        let ev = g
            .resolve_effect(&Effect::Destroy { what: crabomination::effect::Selector::Target(0) }, &crabomination::game::effects::EffectContext {
                targets: vec![Target::Permanent(bear)],
                ..crabomination::game::effects::EffectContext::for_ability(bear, 1, None)
            })
            .expect("destroy");
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(bear).is_some(), back, "owner {owner}");
    }
}

/// Ethereal Haze: "Prevent all damage that would be dealt by creatures this
/// turn" — a creature's ability damage too, not only combat damage.
#[test]
fn ethereal_haze_prevents_a_creatures_ping() {
    let mut g = main_phase();
    let haze = g.add_card_to_hand(1, catalog::ethereal_haze());
    let pyro = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.clear_sickness(pyro);
    let eff = catalog::ethereal_haze().effect;
    let _ = haze;
    g.resolve_effect(&eff, &crabomination::game::effects::EffectContext::for_ability(haze, 1, None)).expect("haze");
    let life = g.players[1].life;
    activate(&mut g, pyro, 0, Some(Target::Player(1))).expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life);
}

/// Vraska, Golgari Queen's emblem: "Whenever a creature you control deals
/// combat damage to a player, that player loses the game" — the damaged
/// player, not one its controller picks (it was a bare `Target(0)`).
#[test]
fn vraska_emblem_names_the_damaged_player() {
    let mut g = crabomination::game::multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let emblem_fx = catalog::vraska_golgari_queen().loyalty_abilities[2].effect.clone();
    let v = g.add_card_to_battlefield(0, catalog::vraska_golgari_queen());
    resolve_trigger(&mut g, v, &emblem_fx);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
        attacker: bear,
        target: crabomination::game::types::AttackTarget::Player(2),
    }]))
    .expect("attack");
    g.step = TurnStep::CombatDamage;
    let ev = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(!g.players[2].is_alive(), "the damaged player loses");
    assert!(g.players[1].is_alive() && g.players[0].is_alive());
}

// ── Rulings pass over pod seat ranks 5051-5450 (2026-12-05) ────────────────

/// Erebos, God of the Dead: "{1}{B}, Pay 2 life: Draw a card." — no creature
/// to sacrifice (that is Erebos, Bleak-Hearted's clause).
#[test]
fn erebos_god_of_the_dead_draws_without_a_sacrifice() {
    let mut g = main_phase();
    let erebos = g.add_card_to_battlefield(0, catalog::erebos_god_of_the_dead());
    g.add_card_to_library(0, catalog::island());
    let hand = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    let idx = catalog::erebos_god_of_the_dead().activated_abilities.iter().position(|a| a.life_cost == 2).expect("draw ability");
    activate(&mut g, erebos, idx, None).expect("no creature needed");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1);
}

/// Dream Trawler: "Discard a card: This creature gains hexproof until end of
/// turn. Tap it."
#[test]
fn dream_trawler_taps_for_hexproof() {
    let mut g = main_phase();
    let dt = g.add_card_to_battlefield(0, catalog::dream_trawler());
    g.add_card_to_hand(0, catalog::island());
    activate(&mut g, dt, 0, None).expect("discard");
    drain_stack(&mut g);
    assert!(g.battlefield_find(dt).unwrap().tapped);
    assert!(g.computed_permanent(dt).unwrap().keywords().contains(&Keyword::Hexproof));
}

/// Azure Beastbinder: "If it's a creature, it also has base power and
/// toughness 2/2" — a noncreature target keeps its printed size.
#[test]
fn azure_beastbinder_sizes_only_creatures() {
    let mut g = main_phase();
    let ab = g.add_card_to_battlefield(0, catalog::azure_beastbinder());
    let ring = g.add_card_to_battlefield(1, catalog::smugglers_copter());
    let fx = catalog::azure_beastbinder().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext {
        targets: vec![Target::Permanent(ring)],
        ..crabomination::game::effects::EffectContext::for_ability(ab, 0, None)
    };
    g.resolve_effect(&fx, &ctx).expect("resolves");
    assert_eq!(g.computed_permanent(ring).unwrap().power, 3, "an uncrewed Vehicle keeps its printed 3/3");
}

// ── Rulings pass over seat ranks 5451-6250 (fortieth run) ───────────────────

fn cast_main(g: &mut GameState, id: CardId) {
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
}

/// Mulch: "Put all land cards revealed this way into your hand" — every land
/// of the four, not one.
#[test]
fn mulch_puts_every_revealed_land_into_hand() {
    let mut g = main_phase();
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(0, catalog::forest());
    }
    let mulch = g.add_card_to_hand(0, catalog::mulch());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast_main(&mut g, mulch);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.name == "Forest").count(), 2);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Grizzly Bears").count(), 2);
}

/// Kaya's Wrath ruling: an indestructible creature you control isn't
/// destroyed "this way" and gains you no life.
#[test]
fn kayas_wrath_counts_only_destroyed_creatures() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::darksteel_myr());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wrath = g.add_card_to_hand(0, catalog::kayas_wrath());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add(Color::Black, 2);
    let life = g.players[0].life;
    cast_main(&mut g, wrath);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 1, "one of yours destroyed; the Myr survived");
}

/// The Omenkeel (Cosima's back face): "You may play lands from among those
/// cards for as long as they remain exiled" — the exiled lands are playable.
#[test]
fn the_omenkeel_lets_you_play_the_exiled_lands() {
    let mut g = main_phase();
    let keel = g.add_card_to_battlefield(0, catalog::cosima_god_of_the_voyage());
    let mut ev = Vec::new();
    g.transform_permanent(keel, &mut ev);
    assert_eq!(g.battlefield_find(keel).unwrap().definition.name, "The Omenkeel");
    g.players[1].library.clear();
    let land = g.add_card_to_library(1, catalog::forest());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(keel);
    g.perform_action(GameAction::Crew { vehicle: keel, crew_creatures: vec![bear] }).expect("crew");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
        attacker: keel,
        target: crabomination::game::types::AttackTarget::Player(1),
    }]))
    .expect("attack");
    g.step = TurnStep::CombatDamage;
    let ev = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    g.step = TurnStep::PostCombatMain;
    assert!(g.exile.iter().any(|c| c.id == land), "exiled");
    g.perform_action(GameAction::PlayLand(land)).expect("play the exiled land");
    assert_eq!(g.battlefield_find(land).map(|c| c.controller), Some(0));
}

/// Strixhaven Stadium: "Whenever a creature deals combat damage to **you**" —
/// in a pod, one opponent hitting another removes no point counter.
#[test]
fn strixhaven_stadium_ignores_opponents_hitting_each_other() {
    use crabomination::card::CounterType;
    let mut g = crabomination::game::multi_player_game(3);
    let stadium = g.add_card_to_battlefield(0, catalog::strixhaven_stadium());
    g.battlefield_find_mut(stadium).unwrap().add_counters(CounterType::Point, 2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
        attacker: bear,
        target: crabomination::game::types::AttackTarget::Player(2),
    }]))
    .expect("attack");
    g.step = TurnStep::CombatDamage;
    let ev = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(g.players[2].life, g.players[0].life - 2, "seat 2 was hit");
    assert_eq!(g.battlefield_find(stadium).unwrap().counter_count(CounterType::Point), 2, "not you: no counter removed");
}
