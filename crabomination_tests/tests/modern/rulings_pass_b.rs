//! Seated cards held to their Scryfall rulings, pod seat ranks 6651+ (the
//! `modern_decks` forty-first run). Each test names the Oracle line it pins.

use crabomination::card::{CardId, CardType, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, StackItem};
use crabomination::game::*;
use crabomination::game::{drain_stack, multi_player_game};
use crabomination::mana::Color;
use crabomination::TurnStep;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn ready(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

/// Resolve `effect` as seat `controller`'s ability of `source`, then its triggers.
fn run_as(g: &mut GameState, source: CardId, controller: usize, effect: &Effect) {
    let ctx = EffectContext::for_ability(source, controller, None);
    let ev = g.resolve_effect(effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn destroy(g: &mut GameState, id: CardId) {
    run_as(g, id, 0, &Effect::Destroy { what: Selector::ExactObjects(vec![id]) });
}

/// Seat `seat` attacks with `attacks`, nobody blocks, combat damage is dealt.
fn swing(g: &mut GameState, seat: usize, attacks: &[(CardId, usize)]) {
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(
        attacks.iter().map(|&(a, p)| Attack { attacker: a, target: AttackTarget::Player(p) }).collect(),
    ))
    .expect("attack");
    drain_stack(g);
    g.step = TurnStep::DeclareBlockers;
    for p in (0..g.players.len()).filter(|&p| p != seat) {
        g.priority.player_with_priority = p;
        let _ = g.perform_action(GameAction::DeclareBlockers(vec![]));
    }
    g.step = TurnStep::CombatDamage;
    g.priority.player_with_priority = seat;
    let ev = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn on_battlefield(g: &GameState, seat: usize, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).count()
}

/// Pattern of Rebirth: "that creature's controller may search their library"
/// — on an opponent's creature, the opponent fetches, not the Aura's owner.
#[test]
fn pattern_of_rebirth_searches_for_the_creatures_controller() {
    let mut g = pod(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::pattern_of_rebirth());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    g.add_card_to_library(0, catalog::hill_giant());
    g.add_card_to_library(1, catalog::hill_giant());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    destroy(&mut g, bear);
    assert_eq!(on_battlefield(&g, 1, "Hill Giant"), 1, "the Bears' controller fetched");
    assert_eq!(on_battlefield(&g, 0, "Hill Giant"), 0);
}

/// Sigil of Sleep: the trigger is the Aura's (CR 603.3a) — its controller,
/// not the enchanted creature's, controls the bounce.
#[test]
fn sigil_of_sleep_trigger_is_the_auras() {
    let mut g = pod(2);
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::hill_giant());
    let aura = g.add_card_to_battlefield(0, catalog::sigil_of_sleep());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(theirs);
    let ctx = EffectContext::for_ability(theirs, 1, None);
    let hit = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(0)), amount: Value::ONE };
    let ev = g.resolve_effect(&hit, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    let ctrl = g.stack.iter().find_map(|s| match s {
        StackItem::Trigger { controller, .. } => Some(*controller),
        _ => None,
    });
    assert_eq!(ctrl, Some(0), "Sigil's controller owns the trigger");
}

/// One with Nature: "you may search your library" — "you" is the Aura's
/// controller, even when the enchanted creature is an opponent's.
#[test]
fn one_with_nature_fetches_for_the_auras_controller() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::one_with_nature());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(theirs);
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(1, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    swing(&mut g, 1, &[(theirs, 0)]);
    assert_eq!(on_battlefield(&g, 0, "Forest"), 1, "the Aura's controller fetched");
    assert_eq!(on_battlefield(&g, 1, "Forest"), 0);
}

/// Skyknight Squire: "three or more +1/+1 counters … it has flying and is a
/// Knight in addition to its other types."
#[test]
fn skyknight_squire_is_a_knight_at_three_counters() {
    let mut g = pod(2);
    let sq = g.add_card_to_battlefield(0, catalog::skyknight_squire());
    let knight = |g: &GameState| {
        g.computed_permanent(sq).unwrap().subtypes().creature_types.contains(&CreatureType::Knight)
    };
    assert!(!knight(&g));
    g.battlefield_find_mut(sq).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    assert!(knight(&g), "a Knight with three counters");
}

/// Ajani, Nacatl Pariah: "you may exile Ajani, then return him … transformed"
/// — declining leaves him on his front face.
#[test]
fn ajani_nacatl_pariah_flip_is_optional() {
    let mut g = pod(2);
    let ajani = g.add_card_to_battlefield(0, catalog::ajani_nacatl_pariah());
    let cat = g.add_card_to_battlefield(0, catalog::sacred_cat());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    destroy(&mut g, cat);
    assert_eq!(g.battlefield_find(ajani).map(|c| c.transformed), Some(false), "declined: still the front face");
}

/// Dokuchi Silencer: "you may discard a creature card" — a land in hand
/// can't pay for the removal.
#[test]
fn dokuchi_silencer_discards_only_a_creature_card() {
    let mut g = pod(2);
    let ninja = ready(&mut g, 0, catalog::dokuchi_silencer());
    let victim = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.add_card_to_hand(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    swing(&mut g, 0, &[(ninja, 1)]);
    assert!(g.battlefield_find(victim).is_some(), "no creature card to discard");
    assert_eq!(g.players[0].hand.len(), 1, "the Forest stays");
}

/// Dina, Essence Brewer: "Sacrifice another creature" — Dina alone can't pay.
#[test]
fn dina_cannot_sacrifice_herself() {
    let mut g = pod(2);
    let dina = ready(&mut g, 0, catalog::dina_essence_brewer());
    g.players[0].mana_pool.add_colorless(2);
    let r = g.perform_action(GameAction::ActivateAbility {
        card_id: dina,
        ability_index: 0,
        target: Some(Target::Permanent(dina)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    });
    assert!(r.is_err(), "no other creature to sacrifice");
    assert!(g.battlefield_find(dina).is_some());
}

/// Fecundity: "that creature's controller may draw a card" — their choice.
#[test]
fn fecundity_draw_is_optional() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::fecundity());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(1, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    destroy(&mut g, bear);
    assert_eq!(g.players[1].hand.len(), 0, "declined the draw");
}

/// Field of Souls: "put into your graveyard" reads the owner — a creature you
/// own under an opponent's control counts; one you merely control doesn't.
#[test]
fn field_of_souls_reads_the_owners_graveyard() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::field_of_souls());
    let mine_lent = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(mine_lent).unwrap().controller = 1;
    let theirs_stolen = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.battlefield_find_mut(theirs_stolen).unwrap().controller = 0;
    destroy(&mut g, theirs_stolen);
    assert_eq!(on_battlefield(&g, 0, "Spirit"), 0, "into its owner's graveyard, not yours");
    destroy(&mut g, mine_lent);
    assert_eq!(on_battlefield(&g, 0, "Spirit"), 1, "your card, your graveyard");
}

/// Sire of Stagnation: "that player exiles the top two cards" — in a pod, only
/// the land's controller, not every opponent.
#[test]
fn sire_of_stagnation_exiles_from_the_lands_controller_only() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::sire_of_stagnation());
    for p in 0..3 {
        for _ in 0..3 {
            g.add_card_to_library(p, catalog::island());
        }
    }
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let land = g.add_card_to_hand(1, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("land");
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.len(), 1, "the land's controller exiled two");
    assert_eq!(g.players[2].library.len(), 3, "the other opponent untouched");
}

/// Sarkhan the Masterless +1: "becomes a 4/4 red Dragon creature" (CR 205.1b)
/// — no longer a planeswalker this turn, so damage removes no loyalty.
#[test]
fn sarkhan_the_masterless_plus_one_is_a_red_dragon_not_a_planeswalker() {
    let mut g = pod(2);
    let sark = g.add_card_to_battlefield(0, catalog::sarkhan_the_masterless());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: sark, ability_index: 0, target: None, x_value: None })
        .expect("+1");
    drain_stack(&mut g);
    let cp = g.computed_permanent(sark).unwrap();
    assert!(cp.card_types().contains(&CardType::Creature));
    assert!(!cp.card_types().contains(&CardType::Planeswalker), "not a planeswalker this turn");
    assert!(cp.colors.contains(Color::Red) && cp.colors.len() == 1, "red");
    assert_eq!((cp.power, cp.toughness), (4, 4));
    let loyalty = g.battlefield_find(sark).unwrap().counter_count(CounterType::Loyalty);
    run_as(&mut g, sark, 1, &Effect::DealDamage { to: Selector::ExactObjects(vec![sark]), amount: Value::Const(2) });
    assert_eq!(g.battlefield_find(sark).map(|c| c.counter_count(CounterType::Loyalty)), Some(loyalty), "no loyalty lost");
}

/// Vaan, Street Thief: "whenever one or more … deal combat damage to a
/// player" has no once-a-turn cap — two players hit, two exiles.
#[test]
fn vaan_triggers_for_each_player_hit() {
    let mut g = pod(3);
    let vaan = ready(&mut g, 0, catalog::vaan_street_thief());
    let pirate = ready(&mut g, 0, catalog::kitesail_freebooter());
    for p in 1..3 {
        g.add_card_to_library(p, catalog::island());
        g.add_card_to_library(p, catalog::island());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false), DecisionAnswer::Bool(false)]));
    swing(&mut g, 0, &[(vaan, 1), (pirate, 2)]);
    assert_eq!(g.players[1].library.len(), 1, "seat 1's top exiled");
    assert_eq!(g.players[2].library.len(), 1, "seat 2's top exiled too");
}

/// The Akroan War III: "each tapped creature deals damage to itself" — the
/// creature is the source, so its lifelink gains its controller life.
#[test]
fn the_akroan_war_creatures_deal_damage_to_themselves() {
    let mut g = pod(2);
    let saga = g.add_card_to_battlefield(0, catalog::the_akroan_war());
    let lifelinker = g.add_card_to_battlefield(1, catalog::vampire_nighthawk());
    g.battlefield_find_mut(lifelinker).unwrap().tapped = true;
    let chapter = catalog::the_akroan_war().saga_chapters[2].1.clone();
    let life = g.players[1].life;
    run_as(&mut g, saga, 0, &chapter);
    assert_eq!(g.players[1].life, life + 2, "lifelink: the Nighthawk dealt the damage");
}

/// Vines of Vastwood: "can't be the target of spells or abilities your
/// opponents control" — not hexproof (ruling): on an opponent's creature it
/// shuts out that opponent, and the caster can still target it.
#[test]
fn vines_of_vastwood_shuts_out_the_casters_opponents() {
    let mut g = pod(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let vines = g.add_card_to_hand(0, catalog::vines_of_vastwood());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell { card_id: vines, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Vines on their Bears");
    drain_stack(&mut g);
    assert!(g.check_target_legality(&Target::Permanent(bear), 1).is_err(), "its own controller can't target it");
    assert!(g.check_target_legality(&Target::Permanent(bear), 0).is_ok(), "the caster still can");
}

fn activate_x(g: &mut GameState, card_id: CardId, ability_index: usize, x: Option<u32>) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::ActivateAbility { card_id, ability_index, target: None, additional_targets: vec![], x_value: x, mode: None })
}

/// Ascendant Evincar: "Other black creatures get +1/+1" — not itself.
#[test]
fn ascendant_evincar_pumps_only_other_black_creatures() {
    let mut g = pod(2);
    let evincar = g.add_card_to_battlefield(0, catalog::ascendant_evincar());
    let cp = g.computed_permanent(evincar).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "printed 3/3");
}

/// Blade of the Oni: "a black Demon in addition to its other colors".
#[test]
fn blade_of_the_oni_adds_black() {
    let mut g = pod(2);
    let host = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let blade = g.add_card_to_battlefield(0, catalog::blade_of_the_oni());
    g.battlefield_find_mut(blade).unwrap().attached_to = Some(host);
    let cp = g.computed_permanent(host).unwrap();
    assert!(cp.colors.contains(Color::White) && cp.colors.contains(Color::Black), "white and black");
}

/// Katara, Water Tribe's Hope: "X can't be 0."
#[test]
fn katara_water_tribes_hope_rejects_x_zero() {
    let mut g = pod(2);
    let katara = g.add_card_to_battlefield(0, catalog::katara_water_tribes_hope());
    assert!(activate_x(&mut g, katara, 0, Some(0)).is_err());
}

/// Lifespinner: "Sacrifice three Spirits" — Lifespinner, a Spirit, is one.
#[test]
fn lifespinner_can_sacrifice_itself() {
    let mut g = pod(2);
    let spinner = ready(&mut g, 0, catalog::lifespinner());
    let others: Vec<_> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::lifespinner())).collect();
    activate_x(&mut g, spinner, 0, None).expect("itself plus two");
    drain_stack(&mut g);
    assert!(g.battlefield_find(spinner).is_none() && others.iter().all(|o| g.battlefield_find(*o).is_none()));
}

/// Myojin of Blooming Dawn: "enters with an indestructible counter … if you
/// cast it from your hand" — a replacement, so it is indestructible on arrival.
#[test]
fn myojin_of_blooming_dawn_enters_indestructible() {
    let mut g = pod(2);
    let myojin = g.add_card_to_hand(0, catalog::myojin_of_blooming_dawn());
    g.players[0].mana_pool.add(Color::White, 3);
    g.players[0].mana_pool.add_colorless(5);
    crabomination::game::cast(&mut g, myojin);
    drain_stack(&mut g);
    let cp = g.computed_permanent(myojin).expect("on the battlefield");
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Indestructible));
}

/// Plargg, Dean of Chaos: "put all revealed cards not cast this way on the
/// bottom" — a declined cast bottoms the found card too.
#[test]
fn plargg_declined_card_goes_to_the_bottom() {
    let mut g = pod(2);
    let plargg = ready(&mut g, 0, catalog::plargg_dean_of_chaos());
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::island());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![])]));
    activate_x(&mut g, plargg, 1, None).expect("dig");
    drain_stack(&mut g);
    assert!(g.exile.iter().all(|c| c.id != bolt), "not left in exile");
    assert!(g.players[0].library.iter().any(|c| c.id == bolt), "bottomed");
}

/// Mardu Siegebreaker: "for each opponent, create a tapped token that's a copy
/// of the exiled card attacking that opponent" — at 3 seats, one token at each.
#[test]
fn mardu_siegebreaker_copies_attack_each_opponent() {
    let mut g = pod(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let sb = g.add_card_to_hand(0, catalog::mardu_siegebreaker());
    for c in [Color::Red, Color::White, Color::Black] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: sb, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear), "the ETB exiled the Bears");
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: sb, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    let token_targets: Vec<AttackTarget> = g
        .attacking
        .iter()
        .filter(|a| g.battlefield_find(a.attacker).is_some_and(|c| c.is_token))
        .map(|a| a.target)
        .collect();
    assert_eq!(token_targets.len(), 2);
    assert!(token_targets.contains(&AttackTarget::Player(1)) && token_targets.contains(&AttackTarget::Player(2)));
}

/// Bounteous Kirin: "gain life equal to that spell's mana value" — X counts
/// on the stack (CR 202.3e, ruling): Nourishing Shoal for X=3 is MV 5.
#[test]
fn bounteous_kirin_reads_x_on_the_stack() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::bounteous_kirin());
    let shoal = g.add_card_to_hand(0, catalog::nourishing_shoal());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell { card_id: shoal, target: None, additional_targets: vec![], mode: None, x_value: Some(3) })
        .expect("cast for X=3");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 5 + 3, "Kirin 5 (MV with X), the Shoal 3");
}

// ── Seat ranks 7451-7850 ────────────────────────────────────────────────────

/// One Last Job: "return target Aura or Equipment card … attached to a
/// creature you control" — the Equipment comes back on your creature.
#[test]
fn one_last_job_returns_equipment_attached() {
    let mut g = pod(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::hill_giant());
    let gear = g.add_card_to_graveyard(0, catalog::bonesplitter());
    let job = g.add_card_to_hand(0, catalog::one_last_job());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: job, spree_modes: vec![2], target: Some(Target::Permanent(gear)), additional_targets: vec![], x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(gear).and_then(|c| c.attached_to), Some(bear));
}

/// Claws of Gix: "Sacrifice a permanent" — Claws itself may be the one.
#[test]
fn claws_of_gix_can_sacrifice_itself() {
    let mut g = pod(2);
    let claws = g.add_card_to_battlefield(0, catalog::claws_of_gix());
    g.players[0].mana_pool.add_colorless(1);
    let life = g.players[0].life;
    activate_x(&mut g, claws, 0, None).expect("sacrifice itself");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 1);
    assert!(g.battlefield_find(claws).is_none());
}

/// Crystal Chimes: "Return all enchantment cards from your graveyard".
#[test]
fn crystal_chimes_returns_every_enchantment() {
    let mut g = pod(2);
    let chimes = g.add_card_to_battlefield(0, catalog::crystal_chimes());
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::rancor());
    }
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(3);
    activate_x(&mut g, chimes, 0, None).expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.name == "Rancor").count(), 3);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Grizzly Bears").count(), 1);
}

/// Piercing Exhale: "target creature you control deals damage" — the creature
/// is the source, so its lifelink gains life.
#[test]
fn piercing_exhale_creature_is_the_source() {
    let mut g = pod(2);
    let hawk = g.add_card_to_battlefield(0, catalog::vampire_nighthawk());
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    let ex = g.add_card_to_hand(0, catalog::piercing_exhale());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: ex, target: Some(Target::Permanent(hawk)), additional_targets: vec![Target::Permanent(giant)], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 2, "lifelink");
    assert!(g.battlefield_find(giant).is_none(), "deathtouch");
}

/// Relic Vial: look-back (ruling) — your only Cleric dying still triggers it.
#[test]
fn relic_vial_hears_its_last_cleric_die() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::relic_vial());
    let cleric = g.add_card_to_battlefield(0, catalog::cathedral_acolyte());
    let theirs = g.players[1].life;
    destroy(&mut g, cleric);
    assert_eq!(g.players[1].life, theirs - 1);
}

/// Starscream, Seeker Leader: "that player becomes the monarch" — the damaged
/// player, not a chosen opponent (3 seats).
#[test]
fn starscream_seeker_leader_crowns_the_damaged_player() {
    let mut g = pod(3);
    let ss = ready(&mut g, 0, catalog::starscream_seeker_leader());
    run_as(&mut g, ss, 0, &Effect::AnimateAsCreature { what: Selector::ExactObjects(vec![ss]), duration: crabomination::effect::Duration::EndOfTurn });
    swing(&mut g, 0, &[(ss, 2)]);
    assert_eq!(g.monarch, Some(2));
}

// ── Seat ranks 7851-8250 ────────────────────────────────────────────────────

/// Winter Orb (current Oracle): while untapped, at most one land untaps.
#[test]
fn winter_orb_lets_one_land_untap() {
    let mut g = pod(2);
    let orb = g.add_card_to_battlefield(0, catalog::winter_orb());
    let lands: Vec<CardId> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::forest())).collect();
    for id in &lands {
        g.battlefield_find_mut(*id).unwrap().tapped = true;
    }
    g.do_untap();
    assert_eq!(lands.iter().filter(|id| !g.battlefield_find(**id).unwrap().tapped).count(), 1);
    for id in &lands {
        g.battlefield_find_mut(*id).unwrap().tapped = true;
    }
    g.battlefield_find_mut(orb).unwrap().tapped = true;
    g.do_untap();
    assert_eq!(lands.iter().filter(|id| !g.battlefield_find(**id).unwrap().tapped).count(), 3, "a tapped Orb is off");
}

/// Ajani Fells the Godsire II: "then put a vigilance counter on a creature you
/// control" — no target, so the new Cat qualifies with no other creature.
#[test]
fn ajani_fells_the_godsire_counter_can_land_on_the_cat() {
    let mut g = pod(2);
    let saga = g.add_card_to_battlefield(0, catalog::ajani_fells_the_godsire());
    let chapter = catalog::ajani_fells_the_godsire().saga_chapters[1].1.clone();
    run_as(&mut g, saga, 0, &chapter);
    let cat = g.battlefield.iter().find(|c| c.is_token && c.controller == 0).expect("Cat").id;
    assert_eq!(g.battlefield_find(cat).unwrap().keyword_counters.get(&crabomination::card::Keyword::Vigilance), Some(&1));
}

/// Jolted Awake: "then you may pay {E}" — declining keeps the energy.
#[test]
fn jolted_awake_payment_is_optional() {
    let mut g = pod(2);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let ja = g.add_card_to_hand(0, catalog::jolted_awake());
    g.players[0].mana_pool.add(Color::White, 1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    g.perform_action(GameAction::CastSpell { card_id: ja, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].energy, 2, "kept the energy");
    assert!(g.battlefield_find(bear).is_none());
}

/// Banon: "pay {1} and discard a card" is one cost — an empty hand draws nothing.
#[test]
fn banon_needs_a_card_to_discard() {
    let mut g = pod(2);
    let banon = ready(&mut g, 0, catalog::banon_the_returners_leader());
    g.add_card_to_library(0, catalog::island());
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    swing(&mut g, 0, &[(banon, 1)]);
    assert_eq!(g.players[0].hand.len(), 0, "no discard, no draw");
}

/// Thijarian Witness: "whenever another creature dies, if it was attacking …
/// alone" — combat is read back to the declaration (CR 506.5, 603.10a); the
/// dying attacker left `attacking` before the filter ran, so it never fired.
#[test]
fn thijarian_witness_hears_a_lone_attacker_die() {
    let mut g = pod(2);
    g.add_card_to_battlefield(1, catalog::thijarian_witness());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    destroy(&mut g, bear);
    assert!(g.exile.iter().any(|c| c.id == bear), "the Witness exiled the lone attacker");
}

// ── Seat ranks 8251-8650 ────────────────────────────────────────────────────

/// Affinity (CR 702.41a): "{1} less for each artifact *you control*" — an
/// opponent's artifacts don't discount Thoughtcast (30 affinity cards counted
/// every seat's).
#[test]
fn cr_702_41a_affinity_counts_only_your_permanents() {
    let mut g = pod(2);
    for _ in 0..4 {
        g.add_card_to_battlefield(1, catalog::sol_ring());
    }
    let tc = g.add_card_to_hand(0, catalog::thoughtcast());
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let r = g.perform_action(GameAction::CastSpell { card_id: tc, target: None, additional_targets: vec![], mode: None, x_value: None });
    assert!(r.is_err(), "{{4}}{{U}} with only {{U}}: their Sol Rings don't count");
    g.add_card_to_battlefield(0, catalog::sol_ring());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell { card_id: tc, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("one of yours: {3}{U}");
}

/// Solar Blaze: "each creature deals damage to itself" — the creature is the
/// source, so lifelink gains its controller life.
#[test]
fn solar_blaze_creatures_are_the_source() {
    let mut g = pod(2);
    g.add_card_to_battlefield(1, catalog::vampire_nighthawk());
    let sb = g.add_card_to_hand(0, catalog::solar_blaze());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpell { card_id: sb, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life + 2);
}

/// Warden of the Inner Sky: "Tap three untapped artifacts and/or creatures you
/// control" — no {T}, so the Warden is one of the three (ruling), sick or not.
#[test]
fn warden_of_the_inner_sky_taps_itself_as_one_of_three() {
    let mut g = pod(2);
    let warden = g.add_card_to_battlefield(0, catalog::warden_of_the_inner_sky());
    g.add_card_to_battlefield(0, catalog::sol_ring());
    g.add_card_to_battlefield(0, catalog::sol_ring());
    g.add_card_to_library(0, catalog::island());
    activate_x(&mut g, warden, 0, None).expect("Warden + two artifacts");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(warden).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Al Bhed Salvagers: "another creature or artifact you control dies" — a
/// Treasure going away drains.
#[test]
fn al_bhed_salvagers_hears_an_artifact_die() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::al_bhed_salvagers());
    let rock = g.add_card_to_battlefield(0, catalog::sol_ring());
    let life = g.players[1].life;
    destroy(&mut g, rock);
    assert_eq!(g.players[1].life, life - 1);
}

/// Rampant Frogantua: "+10/+10 for each player who has lost" — no cap at three.
#[test]
fn rampant_frogantua_counts_every_loser() {
    let mut g = pod(6);
    let frog = g.add_card_to_battlefield(0, catalog::rampant_frogantua());
    for player in g.players.iter_mut().take(5).skip(1) {
        player.life = 0;
    }
    let _ = g.check_state_based_actions();
    assert_eq!(g.computed_permanent(frog).unwrap().power, 3 + 40);
}

/// CR 614.1c / 702.33e — "if this creature was kicked, it enters with N
/// +1/+1 counters" is a replacement, not an ETB trigger: the counters are on
/// it as the spell resolves, with nothing left on the stack to respond to.
/// Same for Myojin of Night's Reach's divinity counter (cast from hand).
#[test]
fn enters_with_counters_are_a_replacement_not_a_trigger() {
    let mut g = pod(2);
    let kavu = g.add_card_to_hand(0, catalog::untamed_kavu());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpellKicked { card_id: kavu, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("kicked");
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.stack.is_empty(), "no ETB trigger to respond to");
    assert_eq!(g.battlefield_find(kavu).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);

    let myojin = g.add_card_to_hand(0, catalog::myojin_of_nights_reach());
    g.players[0].mana_pool.add(Color::Black, 3);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell { card_id: myojin, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.stack.is_empty());
    assert_eq!(g.battlefield_find(myojin).unwrap().counter_count(CounterType::Divinity), 1);
}

// ── ranks 8651-9450 (`modern_decks` forty-second) ───────────────────────────

fn tap_for_mana(g: &mut GameState, seat: usize, card_id: CardId) {
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::ActivateAbility { card_id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
        .expect("mana ability");
    drain_stack(g);
}

/// Avalanche of Sector 7: "an opponent activates an ability of an artifact
/// they control" counts mana abilities (ruling 2025-06-06).
#[test]
fn avalanche_of_sector_7_hears_mana_abilities() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::avalanche_of_sector_7());
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let life = g.players[1].life;
    tap_for_mana(&mut g, 1, ring);
    assert_eq!(g.players[1].life, life - 1);
}

/// Price of Glory: "taps a land for mana" — a mana rock off-turn is spared,
/// a land is destroyed.
#[test]
fn price_of_glory_destroys_only_lands() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::price_of_glory());
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    tap_for_mana(&mut g, 1, ring);
    assert!(g.battlefield_find(ring).is_some(), "not a land");
    tap_for_mana(&mut g, 1, forest);
    assert!(g.battlefield_find(forest).is_none(), "a land tapped off its controller's turn");
}

/// Broadcast Takeover: "Untap them" — the stolen artifacts, not yours.
#[test]
fn broadcast_takeover_untaps_only_the_stolen_artifacts() {
    let mut g = pod(2);
    let mine = g.add_card_to_battlefield(0, catalog::sol_ring());
    let theirs = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.battlefield_find_mut(mine).unwrap().tapped = true;
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    run_as(&mut g, mine, 0, &catalog::broadcast_takeover().effect);
    let t = g.battlefield_find(theirs).unwrap();
    assert_eq!((t.controller, t.tapped), (0, false), "stolen and untapped");
    assert!(g.battlefield_find(mine).unwrap().tapped, "your own rock stays tapped");
}

/// Jace, Architect of Thought +1: "whenever a creature an opponent controls
/// attacks" — whoever it attacks (ruling 2012-10-01).
#[test]
fn jace_architect_plus_one_shrinks_attacks_on_other_players() {
    let mut g = pod(3);
    let jace = g.add_card_to_battlefield(0, catalog::jace_architect_of_thought());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: None, x_value: None })
        .expect("+1");
    drain_stack(&mut g);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let life = g.players[2].life;
    swing(&mut g, 1, &[(bear, 2)]);
    assert_eq!(g.players[2].life, life - 1, "2/2 at -1/-0 hits seat 2 for 1");
}

/// 70,000 Light-Years from Home: "put it into their hand" — the exiled
/// creature's controller gets the basic, not the caster.
#[test]
fn seventy_thousand_light_years_gives_the_basic_to_its_searcher() {
    let mut g = pod(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(1, catalog::plains());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut ctx = EffectContext::for_ability(src, 0, None);
    ctx.targets = vec![crabomination::game::Target::Permanent(bear)];
    let ev = g.resolve_effect(&catalog::seventy_thousand_light_years_from_home().effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.players[1].hand.iter().filter(|c| c.definition.name == "Plains").count(), 1);
    assert!(g.players[0].hand.is_empty());
}

/// "Tap an untapped artifact you control" (no "other"): a lone Lodestone Myr
/// pays with itself, summoning sick or not (CR 302.6 binds only {T}).
#[test]
fn tap_an_untapped_x_you_control_may_tap_the_source() {
    let mut g = pod(2);
    let myr = g.add_card_to_battlefield(0, catalog::lodestone_myr());
    activate_x(&mut g, myr, 0, None).expect("taps itself");
    drain_stack(&mut g);
    let c = g.battlefield_find(myr).unwrap();
    assert!(c.tapped);
    assert_eq!(g.computed_permanent(myr).unwrap().power, 3);
}

/// Gemstone Mine: "enters with three mining counters"; removing one is part
/// of the cost, so with none left it can't be activated.
#[test]
fn gemstone_mine_counter_is_a_cost() {
    let mut g = pod(2);
    let mine = g.add_card_to_hand(0, catalog::gemstone_mine());
    g.perform_action(GameAction::PlayLand(mine)).expect("land drop");
    assert_eq!(g.battlefield_find(mine).unwrap().counter_count(CounterType::Charge), 3);
    g.battlefield_find_mut(mine).unwrap().remove_counters(CounterType::Charge, 3);
    assert!(activate_x(&mut g, mine, 0, None).is_err(), "no counter, no mana");
}

/// Liliana, Heretical Healer: "If you do, create a Zombie" — two creatures
/// dying at once flip her once and make one Zombie (ruling).
#[test]
fn liliana_heretical_healer_makes_one_zombie() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::liliana_heretical_healer());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::hill_giant());
    run_as(&mut g, a, 0, &Effect::Destroy { what: Selector::ExactObjects(vec![a, b]) });
    assert_eq!(on_battlefield(&g, 0, "Zombie"), 1);
}

/// Meltstrider Eulogist: "a creature you control with a +1/+1 counter" —
/// itself included (ruling 2025-07-25).
#[test]
fn meltstrider_eulogist_hears_its_own_death() {
    let mut g = pod(2);
    let m = g.add_card_to_battlefield(0, catalog::meltstrider_eulogist());
    g.battlefield_find_mut(m).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.add_card_to_library(0, catalog::forest());
    destroy(&mut g, m);
    assert_eq!(g.players[0].hand.len(), 1);
}

/// Chance-Met Elves: "Whenever you scry" — a surveil doesn't count.
#[test]
fn chance_met_elves_ignores_surveil() {
    let mut g = pod(2);
    let elves = g.add_card_to_battlefield(0, catalog::chance_met_elves());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::forest());
    }
    run_as(&mut g, elves, 0, &Effect::Surveil { who: PlayerRef::You, amount: Value::ONE });
    assert_eq!(g.battlefield_find(elves).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
    run_as(&mut g, elves, 0, &Effect::Scry { who: PlayerRef::You, amount: Value::ONE });
    assert_eq!(g.battlefield_find(elves).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Red Sun's Twilight: "Destroy up to X target artifacts" — X=1 takes one.
#[test]
fn red_suns_twilight_caps_targets_at_x() {
    let mut g = pod(2);
    let a = g.add_card_to_battlefield(1, catalog::sol_ring());
    let b = g.add_card_to_battlefield(1, catalog::sol_ring());
    let spell = g.add_card_to_hand(0, catalog::red_suns_twilight());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(crabomination::game::Target::Permanent(a)),
        additional_targets: vec![crabomination::game::Target::Permanent(b)],
        mode: None,
        x_value: Some(1),
    });
    drain_stack(&mut g);
    let alive = [a, b].iter().filter(|id| g.battlefield_find(**id).is_some()).count();
    assert!(r.is_err() || alive == 1, "at most one artifact destroyed at X=1");
}

// ── ranks 9451-10250 (`modern_decks` forty-second) ──────────────────────────

/// Make Your Own Luck: "look at the top three … exile a nonland card … put
/// the rest into your hand" — two cards, not a fourth from below.
#[test]
fn make_your_own_luck_hands_over_only_the_rest() {
    let mut g = pod(2);
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let src = g.add_card_to_battlefield(0, catalog::forest());
    run_as(&mut g, src, 0, &catalog::make_your_own_luck().effect);
    let exiled = g.exile.iter().filter(|c| c.definition.name == "Grizzly Bears").count();
    assert_eq!(g.players[0].hand.len() + exiled, 3, "three looked at, three placed");
    assert_eq!(g.players[0].library.len(), 2);
}

/// Perforating Artist: "each opponent loses 3 life unless that player …" —
/// only the opponent who couldn't pay loses, and once.
#[test]
fn punisher_otherwise_hits_only_the_decliner() {
    let mut g = pod(3);
    let artist = g.add_card_to_battlefield(0, catalog::perforating_artist());
    g.add_card_to_hand(1, catalog::forest());
    let (l1, l2) = (g.players[1].life, g.players[2].life);
    run_as(&mut g, artist, 0, &catalog::perforating_artist().triggered_abilities[0].effect);
    assert_eq!(g.players[1].life, l1, "seat 1 discarded");
    assert_eq!(g.players[2].life, l2 - 3, "seat 2 had nothing to give");
}

/// Sun Droplet: "you may remove a charge counter. If you do, you gain 1
/// life" — no counter, no life.
#[test]
fn sun_droplet_needs_a_counter_to_gain() {
    let mut g = pod(2);
    let drop = g.add_card_to_battlefield(0, catalog::sun_droplet());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let life = g.players[0].life;
    let upkeep = catalog::sun_droplet().triggered_abilities.iter().find(|t| matches!(t.event.kind, crabomination::effect::EventKind::StepBegins(_))).unwrap().effect.clone();
    run_as(&mut g, drop, 0, &upkeep);
    assert_eq!(g.players[0].life, life);
}

// ── ranks 10251-11050 (`modern_decks` forty-third) ──────────────────────────

/// Seat `seat` attacks seat `def` with `attackers`; `blocks` are declared,
/// then combat damage is dealt and its triggers resolve.
fn combat(g: &mut GameState, seat: usize, def: usize, attackers: &[CardId], blocks: Vec<(CardId, CardId)>) {
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(
        attackers.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(def) }).collect(),
    ))
    .expect("attack");
    drain_stack(g);
    g.step = TurnStep::DeclareBlockers;
    for p in (0..g.players.len()).filter(|&p| p != seat) {
        g.priority.player_with_priority = p;
        let b = if p == def { blocks.clone() } else { vec![] };
        g.perform_action(GameAction::DeclareBlockers(b)).expect("blocks");
    }
    g.step = TurnStep::CombatDamage;
    g.priority.player_with_priority = seat;
    let ev = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn run_targeted(g: &mut GameState, source: CardId, controller: usize, effect: &Effect, targets: Vec<Target>) {
    let mut ctx = EffectContext::for_ability(source, controller, None);
    ctx.targets = targets;
    let ev = g.resolve_effect(effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// Taunting Elf: "All creatures able to block this creature do so" — one
/// blocker is not enough.
#[test]
fn taunting_elf_draws_every_able_blocker() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::taunting_elf());
    let b1 = ready(&mut g, 1, catalog::grizzly_bears());
    let b2 = ready(&mut g, 1, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: elf, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    let blocks = |g: &GameState, b: Vec<(CardId, CardId)>| g.clone().perform_action(GameAction::DeclareBlockers(b));
    assert!(blocks(&g, vec![(b1, elf)]).is_err(), "the second Bears could block too");
    blocks(&g, vec![(b1, elf), (b2, elf)]).expect("every able blocker blocks");
}

/// Gloomshrieker: "return target permanent card from your graveyard" — an
/// instant is not a legal target.
#[test]
fn gloomshrieker_returns_only_a_permanent_card() {
    let mut g = pod(2);
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let cat = g.add_card_to_hand(0, catalog::gloomshrieker());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    crabomination::game::cast(&mut g, cat);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "the Bolt stays");
}

/// Faith's Fetters: "Enchant permanent" — a land is a legal host.
#[test]
fn faiths_fetters_enchants_a_land() {
    let mut g = pod(2);
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let aura = g.add_card_to_hand(0, catalog::faiths_fetters());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast_at(&mut g, aura, crabomination::game::Target::Permanent(land));
    assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(land));
}

/// Nether Traitor: "another creature is put into YOUR graveyard" — a creature
/// you own that an opponent controls still goes there.
#[test]
fn nether_traitor_hears_its_owners_stolen_creature() {
    let mut g = pod(2);
    let traitor = g.add_card_to_graveyard(0, catalog::nether_traitor());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    destroy(&mut g, bear);
    assert!(g.battlefield_find(traitor).is_some(), "paid {{B}} and returned");
}

/// Kusari-Gama: "deals damage to a BLOCKING creature" — an equipped blocker
/// hitting the attacker it blocks triggers nothing.
#[test]
fn kusari_gama_needs_a_blocking_victim() {
    let mut g = pod(2);
    let attacker = ready(&mut g, 0, catalog::grizzly_bears());
    let bystander = ready(&mut g, 0, catalog::hill_giant());
    let blocker = ready(&mut g, 1, catalog::hill_giant());
    let gama = g.add_card_to_battlefield(1, catalog::kusari_gama());
    g.battlefield_find_mut(gama).unwrap().attached_to = Some(blocker);
    combat(&mut g, 0, 1, &[attacker], vec![(blocker, attacker)]);
    assert_eq!(g.battlefield_find(bystander).map(|c| c.damage), Some(0));
}

/// Sword of Sinew and Steel: "destroy up to one target planeswalker and up
/// to one target artifact" — both, not one or the other.
#[test]
fn sword_of_sinew_and_steel_destroys_a_walker_and_an_artifact() {
    let mut g = pod(2);
    let sword = g.add_card_to_battlefield(0, catalog::sword_of_sinew_and_steel());
    let walker = g.add_card_to_battlefield(1, catalog::jace_architect_of_thought());
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let rider = catalog::sword_of_sinew_and_steel().equipped_bonus.unwrap().triggered_abilities[0].effect.clone();
    use crabomination::game::Target::Permanent;
    run_targeted(&mut g, sword, 0, &rider, vec![Permanent(walker), Permanent(ring)]);
    assert!(g.battlefield_find(walker).is_none() && g.battlefield_find(ring).is_none());
}

/// Etrata: "cloak the top card of that player's library" — the cloaked
/// creature is yours (the ruling exiles it when you leave).
#[test]
fn etrata_cloaks_under_its_controller() {
    let mut g = pod(3);
    let etrata = ready(&mut g, 0, catalog::etrata_deadly_fugitive());
    g.add_card_to_library(2, catalog::grizzly_bears());
    combat(&mut g, 0, 2, &[etrata], vec![]);
    assert_eq!(g.battlefield.iter().filter(|c| c.face_down && c.controller == 0).count(), 1);
    assert!(g.battlefield.iter().all(|c| !(c.face_down && c.controller == 2)));
}

/// Biting-Palm Ninja: "you may remove a menace counter … When you do" — with
/// no counter to remove, nothing is exiled.
#[test]
fn biting_palm_ninja_needs_its_counter() {
    let mut g = pod(2);
    let ninja = ready(&mut g, 0, catalog::biting_palm_ninja());
    let strip = Effect::RemoveKeywordCounter {
        what: Selector::This,
        keyword: crabomination::card::Keyword::Menace,
        amount: Value::Const(5),
    };
    run_as(&mut g, ninja, 0, &strip);
    g.add_card_to_hand(1, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    combat(&mut g, 0, 1, &[ninja], vec![]);
    assert_eq!(g.players[1].hand.len(), 1, "the Bolt stays in hand");
}

/// Greenwarden of Murasa: "you may exile it. If you do, return target card"
/// — a Greenwarden already gone from the graveyard returns nothing
/// (`may_cost`'s move-this arm).
#[test]
fn greenwarden_returns_only_if_exiled() {
    let mut g = pod(2);
    let warden = g.add_card_to_battlefield(0, catalog::greenwarden_of_murasa());
    // Already exiled from the graveyard in response.
    run_as(&mut g, warden, 0, &Effect::Exile { what: Selector::This });
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let dies = catalog::greenwarden_of_murasa().triggered_abilities[1].effect.clone();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    run_targeted(&mut g, warden, 0, &dies, vec![crabomination::game::Target::Permanent(bear)]);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "no exile this resolution — no return");
}

/// Academy Wall: "This ability triggers only once each turn" — a declined
/// loot still spends the turn's trigger.
#[test]
fn academy_wall_declined_loot_spends_the_turn() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::academy_wall());
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::island());
    }
    let b1 = g.add_card_to_hand(0, catalog::lightning_bolt());
    let b2 = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 2);
    // Decline the first loot; a second trigger would take the next answer.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false), DecisionAnswer::Bool(true)]));
    crabomination::game::cast_at(&mut g, b1, crabomination::game::Target::Player(1));
    crabomination::game::cast_at(&mut g, b2, crabomination::game::Target::Player(1));
    assert_eq!(g.players[0].library.len(), 4, "no second trigger, no draw");
}

/// Gev, Scaled Scorch: other creatures "enter with" the counters however
/// they enter — a token too.
#[test]
fn gev_counts_tokens_entering() {
    let mut g = pod(3);
    let gev = g.add_card_to_battlefield(0, catalog::gev_scaled_scorch());
    run_as(&mut g, gev, 0, &Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE });
    run_as(&mut g, gev, 0, &catalog::raise_the_alarm().effect);
    let soldiers: Vec<_> = g.battlefield.iter().filter(|c| c.controller == 0 && c.id != gev).collect();
    assert_eq!(soldiers.len(), 2);
    assert!(soldiers.iter().all(|c| c.counter_count(CounterType::PlusOnePlusOne) == 2), "two opponents lost life");
}

/// Whirlwind Technique: "Target player draws two cards, then discards a card".
#[test]
fn whirlwind_technique_loots_the_target_player() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::island());
    }
    let spell = g.add_card_to_hand(0, catalog::whirlwind_technique());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(4);
    crabomination::game::cast_at(&mut g, spell, crabomination::game::Target::Player(1));
    assert_eq!(g.players[1].hand.len(), 1, "seat 1 drew two, discarded one");
    assert_eq!(g.players[0].hand.len(), 0);
}

// ── ranks 11051-11850 (`modern_decks` forty-third) ──────────────────────────

/// Wild Roads: "enters tapped unless you control a Mount or Vehicle" is a CR
/// 614.1c replacement — tapped on arrival, no trigger to answer.
#[test]
fn cr_614_1c_wild_roads_enters_tapped_without_a_trigger() {
    let mut g = pod(2);
    let land = g.add_card_to_hand(0, catalog::wild_roads());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    assert!(g.battlefield_find(land).unwrap().tapped, "tapped as it entered");
    assert!(g.stack.is_empty(), "no enters trigger");
}

/// Voidmage Prodigy: "Sacrifice a Wizard" — the Prodigy may sacrifice itself.
#[test]
fn voidmage_prodigy_can_sacrifice_itself() {
    let mut g = pod(2);
    let prodigy = ready(&mut g, 0, catalog::voidmage_prodigy());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt");
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: prodigy,
        ability_index: 0,
        target: Some(crabomination::game::Target::Permanent(bolt)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("the Prodigy pays with itself");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 20, "the Bolt was countered");
}

/// Tempest Djinn: "+1/+0 for each BASIC Island you control".
#[test]
fn tempest_djinn_counts_only_basic_islands() {
    let mut g = pod(2);
    let djinn = g.add_card_to_battlefield(0, catalog::tempest_djinn());
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::watery_grave());
    assert_eq!(g.computed_permanent(djinn).unwrap().power, 1);
}

/// Show and Tell: "an artifact, creature, enchantment, or land card" — a
/// planeswalker stays in hand.
#[test]
fn show_and_tell_skips_planeswalkers() {
    let mut g = pod(2);
    let jace = g.add_card_to_hand(0, catalog::jace_architect_of_thought());
    run_as(&mut g, jace, 0, &catalog::show_and_tell().effect);
    assert!(g.battlefield_find(jace).is_none(), "a planeswalker can't be put in");
}

/// Myriad Construct: "When THIS creature becomes the target of a spell" — a
/// Bolt at another creature leaves it alone.
#[test]
fn myriad_construct_hears_only_itself_targeted() {
    let mut g = pod(2);
    let construct = g.add_card_to_battlefield(0, catalog::myriad_construct());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    crabomination::game::cast_at(&mut g, bolt, crabomination::game::Target::Permanent(bear));
    assert!(g.battlefield_find(construct).is_some());
}

/// Blood Curdle: "Put a menace counter on A creature you control" — one.
#[test]
fn blood_curdle_marks_one_creature() {
    let mut g = pod(2);
    let mine = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::blood_curdle());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast_at(&mut g, spell, crabomination::game::Target::Permanent(victim));
    let marked = mine
        .iter()
        .filter(|id| g.computed_permanent(**id).unwrap().keywords().contains(&crabomination::card::Keyword::Menace))
        .count();
    assert_eq!(marked, 1);
}

/// Blood Clock: "that player returns a permanent they control to its OWNER's
/// hand" — a stolen permanent goes home.
#[test]
fn blood_clock_returns_to_the_owner() {
    let mut g = pod(2);
    let clock = g.add_card_to_battlefield(0, catalog::blood_clock());
    let stolen = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().controller = 1;
    g.active_player_idx = 1;
    g.players[1].life = 1; // can't pay 2 life
    let upkeep = catalog::blood_clock().triggered_abilities[0].effect.clone();
    run_as(&mut g, clock, 0, &upkeep);
    assert!(g.players[0].hand.iter().any(|c| c.id == stolen), "its owner's hand");
}

/// Bring the Ending: "if ITS CONTROLLER has three or more poison counters" —
/// another poisoned opponent doesn't harden the counter.
#[test]
fn bring_the_ending_reads_the_spells_controller() {
    let mut g = pod(3);
    g.players[2].poison_counters = 3;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt");
    let spell = g.add_card_to_hand(0, catalog::bring_the_ending());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    crabomination::game::cast_at(&mut g, spell, crabomination::game::Target::Permanent(bolt));
    assert_eq!(g.players[0].life, 17, "seat 1 paid {{2}}; the Bolt resolved");
}

// ── ranks 11851-12650 (`modern_decks` forty-third) ──────────────────────────

/// Honden of Infinite Rage: "damage … equal to the number of Shrines you
/// control" — one Shrine, one damage (it dealt twice that).
#[test]
fn honden_of_infinite_rage_deals_one_per_shrine() {
    let mut g = pod(2);
    let honden = g.add_card_to_battlefield(0, catalog::honden_of_infinite_rage());
    let upkeep = catalog::honden_of_infinite_rage().triggered_abilities[0].effect.clone();
    run_targeted(&mut g, honden, 0, &upkeep, vec![crabomination::game::Target::Player(1)]);
    assert_eq!(g.players[1].life, 19);
}

/// Mortuary (and the "put into YOUR graveyard" family): the owner's
/// graveyard — a creature you own dying under an opponent tops your library.
#[test]
fn mortuary_hears_the_owners_graveyard() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::mortuary());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    let stolen = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    destroy(&mut g, bear);
    destroy(&mut g, stolen);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(bear), "ours, though stolen");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == stolen), "theirs stays");
}

/// Dirtcowl Wurm: "Whenever an opponent plays a land" — a land put onto the
/// battlefield isn't played (ruling).
#[test]
fn dirtcowl_wurm_ignores_put_lands() {
    let mut g = pod(2);
    let wurm = g.add_card_to_battlefield(0, catalog::dirtcowl_wurm());
    g.move_card_to_battlefield_for_test(1, catalog::forest());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Play with Fire: "If a player is dealt damage this way, scry 1" — at a
/// creature, no scry (the library order is untouched).
#[test]
fn play_with_fire_scries_only_off_a_player() {
    let mut g = pod(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::play_with_fire());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.decider = Box::new(ScriptedDecider::new([]));
    crabomination::game::cast_at(&mut g, spell, crabomination::game::Target::Permanent(bear));
    assert!(g.battlefield_find(bear).is_none());
    let face = g.add_card_to_hand(0, catalog::play_with_fire());
    g.players[0].mana_pool.add(Color::Red, 1);
    crabomination::game::cast_at(&mut g, face, crabomination::game::Target::Player(1));
    assert_eq!(g.players[1].life, 18);
}

// ── ranks 12651-13450 (`modern_decks` forty-fourth) ─────────────────────────

/// Black Sun's Twilight: "return a creature card with mana value X or less" —
/// at X=5 a six-drop stays in the graveyard and the two-drop comes back.
#[test]
fn black_suns_twilight_caps_the_return_at_x() {
    let mut g = pod(2);
    let big = g.add_card_to_graveyard(0, catalog::craw_wurm());
    let small = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let src = g.add_card_to_battlefield(0, catalog::black_suns_twilight());
    let mut ctx = EffectContext::for_ability(src, 0, None);
    ctx.x_value = 5;
    ctx.targets = vec![Target::Permanent(g.add_card_to_battlefield(1, catalog::hill_giant()))];
    g.resolve_effect(&catalog::black_suns_twilight().effect, &ctx).unwrap();
    assert!(g.battlefield_find(small).is_some_and(|c| c.tapped), "MV 2 returns tapped");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == big), "MV 6 > X stays");
}

/// Slick Sequence: "If you've cast another spell this turn" — itself alone
/// doesn't count.
#[test]
fn slick_sequence_needs_another_spell() {
    let mut g = pod(2);
    let spell = g.add_card_to_hand(0, catalog::slick_sequence());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.decider = Box::new(ScriptedDecider::new([]));
    crabomination::game::cast_at(&mut g, spell, Target::Player(1));
    assert_eq!(g.players[1].life, 18);
    assert!(g.players[0].hand.is_empty(), "no draw off itself");
}

/// CR 119.4 — life is payable at a total equal to the amount: Umbilicus's
/// player at exactly 2 life may pay and keep their permanents.
#[test]
fn cr_119_4_umbilicus_payable_at_exactly_two_life() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::umbilicus());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].life = 2;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let upkeep = catalog::umbilicus().triggered_abilities[0].effect.clone();
    run_as(&mut g, src, 0, &upkeep);
    assert!(g.battlefield_find(bear).is_some(), "paid, kept");
    assert_eq!(g.players[0].life, 0);
}

/// Blight Herder: "put two cards your opponents own from exile … If you do" —
/// one exiled card isn't enough for the Scions.
#[test]
fn blight_herder_needs_two_cards_to_process() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::blight_herder());
    let lone = g.add_card_to_exile(1, catalog::grizzly_bears());
    let body = catalog::blight_herder().triggered_abilities[0].effect.clone();
    run_as(&mut g, src, 0, &body);
    assert!(g.exile.iter().any(|c| c.id == lone), "nothing processed");
    assert_eq!(on_battlefield(&g, 0, "Eldrazi Scion"), 0);
}

/// Bind (and Squelch, Azorius Guildmage, Rust, Ouphe Vandals):
/// "Counter target activated ability" — a triggered ability is no target.
#[test]
fn bind_targets_only_activated_abilities() {
    use crabomination::game::types::TriggerPush;
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let gain = Effect::GainLife { who: Selector::You, amount: Value::Const(1) };
    g.push_stack(TriggerPush::new(src, 1, gain.clone()).build());
    g.push_stack(TriggerPush::new(src, 1, gain).activated(true).build());
    let ids: Vec<CardId> = g.stack.iter().filter_map(|si| match si {
        StackItem::Trigger { ability_id, .. } => Some(CardId(*ability_id)),
        _ => None,
    }).collect();
    let guildmage = catalog::azorius_guildmage().activated_abilities.last().unwrap().effect.clone();
    for (name, effect) in [
        ("Bind", catalog::bind().effect),
        ("Squelch", catalog::squelch().effect),
        ("Azorius Guildmage", guildmage),
    ] {
        let filter = effect.target_filter_for_slot(0).unwrap().clone();
        let legal = g.legal_targets_for_filter(&filter, false, 0, None);
        assert_eq!(legal, vec![Target::Permanent(ids[1])], "{name}: the activated one only");
    }
}

/// CR 701.41a — support on a permanent puts counters on "other" creatures.
#[test]
fn cr_701_41a_support_skips_its_own_source() {
    let mut g = pod(2);
    let aux = g.add_card_to_battlefield(0, catalog::aerie_auxiliary());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let body = catalog::aerie_auxiliary().triggered_abilities[0].effect.clone();
    let filter = body.target_filter_for_slot(0).unwrap().clone();
    let legal = g.legal_targets_for_filter(&filter, false, 0, Some(aux));
    assert!(legal.contains(&Target::Permanent(bear)));
    assert!(!legal.contains(&Target::Permanent(aux)), "not itself");
}

/// Sunstar Chaplain: "Remove a +1/+1 counter from a creature you control" —
/// another creature's counter pays.
#[test]
fn sunstar_chaplain_pays_with_another_creatures_counter() {
    let mut g = pod(2);
    let chaplain = ready(&mut g, 0, catalog::sunstar_chaplain());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let victim = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: chaplain, ability_index: 0, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).unwrap().tapped);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Archon of the Wild Rose: "enchanted by Auras you control" — an
/// opponent's Aura on your creature doesn't make it a 4/4 flier.
#[test]
fn archon_of_the_wild_rose_ignores_opponents_auras() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::archon_of_the_wild_rose());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(1, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2);
}

// ── ranks 13451-14250 (`modern_decks` forty-fourth) ─────────────────────────

/// Kalemne, Disciple of Iroas is a 3/3 with no experience counters.
#[test]
fn kalemne_is_three_three_base() {
    let mut g = pod(2);
    let k = g.add_card_to_battlefield(0, catalog::kalemne_disciple_of_iroas());
    let c = g.computed_permanent(k).unwrap();
    assert_eq!((c.power, c.toughness), (3, 3));
}

/// Inspiring Veteran: "Other Knights you control get +1/+1" — not a Bear.
#[test]
fn inspiring_veteran_pumps_only_knights() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::inspiring_veteran());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let knight = g.add_card_to_battlefield(0, catalog::inspiring_veteran());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2);
    assert_eq!(g.computed_permanent(knight).unwrap().power, 3, "the other Veteran is a Knight");
}

/// Eater of the Dead: "If this creature is tapped" is checked on resolution —
/// a second stacked activation finds it untapped and exiles nothing.
#[test]
fn eater_of_the_dead_rechecks_tapped() {
    let mut g = pod(2);
    let eater = g.add_card_to_battlefield(0, catalog::eater_of_the_dead());
    let corpse = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let body = catalog::eater_of_the_dead().activated_abilities[0].effect.clone();
    run_targeted(&mut g, eater, 0, &body, vec![Target::Permanent(corpse)]);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == corpse), "untapped: nothing");
    g.battlefield_find_mut(eater).unwrap().tapped = true;
    run_targeted(&mut g, eater, 0, &body, vec![Target::Permanent(corpse)]);
    assert!(g.exile.iter().any(|c| c.id == corpse));
    assert!(!g.battlefield_find(eater).unwrap().tapped);
}

/// CR 702.156a — Ravenous draws off the X chosen on cast, not its counters.
#[test]
fn cr_702_156a_ravenous_reads_x_not_counters() {
    let mut g = pod(2);
    let guard = g.add_card_to_battlefield(0, catalog::tyrant_guard());
    let etb = catalog::tyrant_guard().triggered_abilities[0].effect.clone();
    g.add_card_to_library(0, catalog::forest());
    let hand = g.players[0].hand.len();
    let mut ctx = EffectContext::for_ability(guard, 0, None);
    ctx.x_value = 5;
    g.resolve_effect(&etb, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), hand + 1, "X=5 with no counters still draws");
}

// ── ranks 14251-15050 (`modern_decks` forty-fourth) ─────────────────────────

/// Mogg Infestation: "for each creature that died this way" — a creature that
/// died earlier in the turn doesn't add Goblins.
#[test]
fn mogg_infestation_counts_only_this_resolution() {
    let mut g = pod(2);
    let early = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    destroy(&mut g, early);
    g.add_card_to_battlefield(1, catalog::hill_giant());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    run_targeted(&mut g, src, 0, &catalog::mogg_infestation().effect, vec![Target::Player(1)]);
    assert_eq!(on_battlefield(&g, 1, "Goblin"), 2, "one creature died this way");
}

/// Mardu Woe-Reaper: "target creature card from a graveyard" — never a
/// creature on the battlefield.
#[test]
fn mardu_woe_reaper_targets_only_graveyard_cards() {
    let mut g = pod(2);
    let reaper = g.add_card_to_battlefield(0, catalog::mardu_woe_reaper());
    let live = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let dead = g.add_card_to_graveyard(1, catalog::hill_giant());
    let body = catalog::mardu_woe_reaper().triggered_abilities[0].effect.clone();
    let filter = body.target_filter_for_slot(0).unwrap().clone();
    let legal = g.legal_targets_for_filter(&filter, false, 0, Some(reaper));
    assert!(!legal.contains(&Target::Permanent(live)));
    assert!(legal.contains(&Target::Permanent(dead)));
}

/// Lord Xander: "sacrifices half the nonland permanents" — lands never go.
#[test]
fn lord_xander_sacrifices_only_nonland_permanents() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::lord_xander_the_collector());
    for _ in 0..4 {
        g.add_card_to_battlefield(1, catalog::forest());
    }
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::hill_giant());
    let dies = catalog::lord_xander_the_collector().triggered_abilities.last().unwrap().effect.clone();
    run_targeted(&mut g, src, 0, &dies, vec![Target::Player(1)]);
    assert_eq!(on_battlefield(&g, 1, "Forest"), 4);
    assert_eq!(on_battlefield(&g, 1, "Grizzly Bears") + on_battlefield(&g, 1, "Hill Giant"), 1);
}

/// Clarion Conqueror: "Activated abilities of … planeswalkers can't be
/// activated" — a loyalty ability is refused.
#[test]
fn clarion_conqueror_locks_loyalty_abilities() {
    let mut g = pod(2);
    g.add_card_to_battlefield(1, catalog::clarion_conqueror());
    let walker = g.add_card_to_battlefield(0, catalog::liliana_vess());
    assert!(g
        .perform_action(GameAction::ActivateLoyaltyAbility { card_id: walker, ability_index: 0, target: Some(Target::Player(1)), x_value: None })
        .is_err());
}

// ── ranks 15051-15850 (`modern_decks` forty-fifth) ──────────────────────────

/// Titan Hunter: "if no creatures died this turn" is an intervening if (CR
/// 603.4) — a creature dying with the trigger on the stack stops the damage.
#[test]
fn cr_603_4_titan_hunter_rechecks_on_resolution() {
    let mut g = pod(2);
    let hunter = g.add_card_to_battlefield(0, catalog::titan_hunter());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    let life = g.players[0].life;
    let body = catalog::titan_hunter().triggered_abilities[0].effect.clone();
    run_as(&mut g, hunter, 0, &body);
    assert_eq!(g.players[0].life, life, "a creature died: no damage");
}

/// Zhalfirin Crusader: "The next 1 damage … is dealt to any target instead" —
/// one point of a 2-damage hit moves; the rest stays on the Crusader.
#[test]
fn zhalfirin_crusader_redirects_one_point() {
    let mut g = pod(2);
    let crusader = g.add_card_to_battlefield(0, catalog::zhalfirin_crusader());
    let body = catalog::zhalfirin_crusader().activated_abilities[0].effect.clone();
    run_targeted(&mut g, crusader, 0, &body, vec![Target::Player(1)]);
    let life = g.players[1].life;
    let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    run_as(&mut g, src, 1, &Effect::DealDamage { to: Selector::ExactObjects(vec![crusader]), amount: Value::Const(2) });
    assert_eq!(g.players[1].life, life - 1);
    assert_eq!(g.battlefield_find(crusader).map(|c| c.damage), Some(1));
}

/// Akuta, Born of Ash: "you may sacrifice a Swamp. If you do, return" — with
/// no Swamp it stays in the graveyard.
#[test]
fn akuta_needs_a_swamp_to_return() {
    let mut g = pod(2);
    let akuta = g.add_card_to_graveyard(0, catalog::akuta_born_of_ash());
    let body = catalog::akuta_born_of_ash().triggered_abilities[0].effect.clone();
    run_as(&mut g, akuta, 0, &body);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == akuta));
}

/// Alpha Status: "each other creature on the battlefield that shares a
/// creature type" — an opponent's Bear counts for my Bear.
#[test]
fn alpha_status_counts_every_controllers_creatures() {
    let mut g = pod(2);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::alpha_status());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(mine);
    assert_eq!(g.computed_permanent(mine).unwrap().power, 4);
}

/// Angrath, Minotaur Pirate +2: "each creature that player or that
/// planeswalker's controller controls" — aimed at a planeswalker.
#[test]
fn angrath_plus_two_hits_the_planeswalkers_controllers_creatures() {
    let mut g = pod(2);
    let angrath = g.add_card_to_battlefield(0, catalog::angrath_minotaur_pirate());
    let walker = g.add_card_to_battlefield(1, catalog::liliana_vess());
    let elf = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let plus = catalog::angrath_minotaur_pirate().loyalty_abilities[0].effect.clone();
    run_targeted(&mut g, angrath, 0, &plus, vec![Target::Permanent(walker)]);
    assert!(g.battlefield_find(elf).is_none(), "the 1/1 Elf died");
}

/// Asmoranomardicadaistinaculdacar: "Target creature deals 6 damage to itself"
/// — it is the source, so a lifelinker's controller gains 6.
#[test]
fn asmoranomardicadaistinaculdacar_makes_the_creature_the_source() {
    let mut g = pod(2);
    let asmo = g.add_card_to_battlefield(0, catalog::asmoranomardicadaistinaculdacar());
    let hawk = g.add_card_to_battlefield(1, catalog::vampire_nighthawk());
    let life = g.players[1].life;
    let body = catalog::asmoranomardicadaistinaculdacar().activated_abilities[0].effect.clone();
    run_targeted(&mut g, asmo, 0, &body, vec![Target::Permanent(hawk)]);
    assert_eq!(g.players[1].life, life + 6);
}

/// Bitter Downfall: "Its controller loses 2 life" — a stolen creature's
/// controller, not its owner.
#[test]
fn bitter_downfall_drains_the_controller() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let stolen = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    let (l0, l1) = (g.players[0].life, g.players[1].life);
    run_targeted(&mut g, src, 0, &catalog::bitter_downfall().effect, vec![Target::Permanent(stolen)]);
    assert_eq!((g.players[0].life, g.players[1].life), (l0 - 2, l1));
}

/// Cindering Cutthroat "enters with a +1/+1 counter … if an opponent lost life
/// this turn" — a replacement (CR 614.1c): the counter is there on entry.
#[test]
fn cr_614_1c_cindering_cutthroat_enters_with_its_counter() {
    let mut g = pod(2);
    g.players[1].lost_life_this_turn = true;
    let c = g.add_card_to_hand(0, catalog::cindering_cutthroat());
    g.players[0].mana_pool.add(Color::Black, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    g.perform_action(GameAction::PassPriority).ok();
    g.perform_action(GameAction::PassPriority).ok();
    assert_eq!(g.battlefield_find(c).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert!(g.stack.is_empty(), "no ETB trigger on the stack");
}

/// Bioengineered Future: creatures enter with a +1/+1 counter per land that
/// entered under your control this turn.
#[test]
fn bioengineered_future_counts_lands_that_entered() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::bioengineered_future());
    g.players[0].lands_entered_this_turn = 2;
    let bear = g.move_card_to_battlefield_for_test(0, catalog::grizzly_bears());
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

// ── ranks 16251-17050 (`modern_decks` forty-sixth) ──────────────────────────

/// Kiku's Shadow: "Target creature deals damage to itself" — the creature is
/// the source, so its lifelink pays its controller.
#[test]
fn kikus_shadow_makes_the_creature_the_source() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hawk = g.add_card_to_battlefield(1, catalog::vampire_nighthawk());
    let life = g.players[1].life;
    run_targeted(&mut g, src, 0, &catalog::kikus_shadow().effect, vec![Target::Permanent(hawk)]);
    assert_eq!(g.players[1].life, life + 2);
}

/// Greenbelt Rampager: "pay {E}{E}. If you can't, return it … and you get {E}"
/// — with no energy it bounces and leaves one.
#[test]
fn greenbelt_rampager_bounces_without_energy() {
    let mut g = pod(2);
    let r = g.add_card_to_battlefield(0, catalog::greenbelt_rampager());
    let body = catalog::greenbelt_rampager().triggered_abilities[0].effect.clone();
    run_as(&mut g, r, 0, &body);
    assert!(g.battlefield_find(r).is_none(), "returned to hand");
    assert_eq!(g.players[0].energy, 1);
}

/// Mistmoon Griffin: "exile it, then return the top creature card" — the
/// Griffin can't return itself.
#[test]
fn mistmoon_griffin_exiles_itself() {
    let mut g = pod(2);
    let griffin = g.add_card_to_graveyard(0, catalog::mistmoon_griffin());
    let body = catalog::mistmoon_griffin().triggered_abilities[0].effect.clone();
    run_as(&mut g, griffin, 0, &body);
    assert!(g.exile.iter().any(|c| c.id == griffin));
    assert!(g.battlefield_find(griffin).is_none());
}

/// CR 305.1 — Pangosaur: "Whenever a player plays a land" — a land put onto
/// the battlefield by an effect isn't played.
#[test]
fn cr_305_1_pangosaur_ignores_a_land_put_onto_the_battlefield() {
    let mut g = pod(2);
    let pango = g.add_card_to_battlefield(0, catalog::pangosaur());
    let land = g.add_card_to_hand(0, catalog::forest());
    run_as(&mut g, pango, 0, &Effect::Move {
        what: Selector::ExactObjects(vec![land]),
        to: crabomination::effect::ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    });
    assert!(g.battlefield_find(pango).is_some(), "no land was played");
    let played = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(played)).expect("play");
    drain_stack(&mut g);
    assert!(g.battlefield_find(pango).is_none(), "a played land returns it");
}

/// Narset, Jeskai Waymaster (2025 ruling): an empty hand can be discarded and
/// you still draw.
#[test]
fn narset_jeskai_waymaster_draws_off_an_empty_hand() {
    let mut g = pod(2);
    let narset = g.add_card_to_battlefield(0, catalog::narset_jeskai_waymaster());
    g.players[0].hand.clear();
    g.players[0].spells_cast_this_game_turn = 2;
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::forest());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let body = catalog::narset_jeskai_waymaster().triggered_abilities[0].effect.clone();
    run_as(&mut g, narset, 0, &body);
    assert_eq!(g.players[0].hand.len(), 2);
}

/// CR 121.2a — Living Conundrum: a draw from an empty library is skipped, so
/// it doesn't lose the game.
#[test]
fn cr_121_2a_living_conundrum_skips_the_empty_library_draw() {
    let mut g = pod(2);
    let c = g.add_card_to_battlefield(0, catalog::living_conundrum());
    g.players[0].library.clear();
    run_as(&mut g, c, 0, &Effect::Draw { who: Selector::You, amount: Value::Const(1) });
    g.check_state_based_actions();
    assert!(!g.players[0].eliminated);
}

/// Kylox, Visionary Inventor: "sacrifice any number of other creatures" — a
/// headless seat may keep its board (zero is a number).
#[test]
fn kylox_sacrifice_is_any_number() {
    let mut g = pod(2);
    let kylox = g.add_card_to_battlefield(0, catalog::kylox_visionary_inventor());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let body = catalog::kylox_visionary_inventor().triggered_abilities[0].effect.clone();
    run_as(&mut g, kylox, 0, &body);
    assert!(g.battlefield_find(bear).is_some());
}

/// Mordenkainen's Polymorph: "becomes a Dragon … (It loses all other creature
/// types.)"
#[test]
fn mordenkainens_polymorph_replaces_creature_types() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    run_targeted(&mut g, src, 0, &catalog::mordenkainens_polymorph().effect, vec![Target::Permanent(bear)]);
    let c = g.computed_permanent(bear).unwrap();
    assert_eq!((c.power, c.toughness), (4, 4));
    assert_eq!(c.subtypes().creature_types, vec![CreatureType::Dragon]);
}

/// Daring Thief: "exchange control of target nonland permanent you control and
/// target permanent an opponent controls" — it actually swaps.
#[test]
fn daring_thief_swaps_its_two_targets() {
    let mut g = pod(2);
    let thief = g.add_card_to_battlefield(0, catalog::daring_thief());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    let Effect::MayDo { body, .. } = catalog::daring_thief().triggered_abilities[0].effect.clone() else {
        panic!("may")
    };
    run_targeted(&mut g, thief, 0, &body, vec![Target::Permanent(mine), Target::Permanent(theirs)]);
    assert_eq!(g.battlefield_find(mine).unwrap().controller, 1);
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0);
}

/// Fog Patch: "Cast this spell only during the declare blockers step" — not
/// in the combat damage step.
#[test]
fn fog_patch_is_declare_blockers_step_only() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    g.step = TurnStep::CombatDamage;
    let c = g.add_card_to_hand(0, catalog::fog_patch());
    g.players[0].mana_pool.add(Color::Green, 2);
    let cast = GameAction::CastSpell { card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
}

/// Nantuko Cultivator: "you may discard any number of land cards" — never a
/// nonland card.
#[test]
fn nantuko_cultivator_discards_only_lands() {
    let mut g = pod(2);
    let cult = g.add_card_to_battlefield(0, catalog::nantuko_cultivator());
    g.players[0].hand.clear();
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.add_card_to_hand(0, catalog::forest());
    let body = catalog::nantuko_cultivator().triggered_abilities[0].effect.clone();
    run_as(&mut g, cult, 0, &body);
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt));
}

// ── ranks 17051-17850 (`modern_decks` forty-sixth) ──────────────────────────

/// Self-Destruct: "Target creature you control deals X damage to any other
/// target and X damage to itself" — the creature is the source (lifelink).
#[test]
fn self_destruct_makes_the_creature_the_source() {
    let mut g = pod(2);
    let hawk = g.add_card_to_battlefield(0, catalog::vampire_nighthawk());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[0].life;
    run_targeted(&mut g, src, 0, &catalog::self_destruct().effect, vec![Target::Permanent(hawk), Target::Player(1)]);
    assert_eq!(g.players[0].life, life + 4, "two lifelinked hits of 2");
}

/// Sisters of Stone Death: "Put a creature card exiled with it onto the
/// battlefield" — one card, not all of them.
#[test]
fn sisters_of_stone_death_returns_one_card() {
    let mut g = pod(2);
    let sisters = g.add_card_to_battlefield(0, catalog::sisters_of_stone_death());
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::hill_giant());
    run_as(&mut g, sisters, 0, &Effect::ExileTaggedWithSource { what: Selector::ExactObjects(vec![a, b]) });
    let body = catalog::sisters_of_stone_death().activated_abilities[2].effect.clone();
    run_as(&mut g, sisters, 0, &body);
    let back = [a, b].iter().filter(|id| g.battlefield_find(**id).is_some()).count();
    assert_eq!(back, 1);
}

/// Rowdy Snowballers: "tap target creature an opponent controls and put a
/// stun counter on it".
#[test]
fn rowdy_snowballers_stuns() {
    let mut g = pod(2);
    let r = g.add_card_to_battlefield(0, catalog::rowdy_snowballers());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let body = catalog::rowdy_snowballers().triggered_abilities[0].effect.clone();
    run_targeted(&mut g, r, 0, &body, vec![Target::Permanent(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::Stun), 1);
}

/// Recall: "return a card … for each card discarded this way" — not the whole
/// graveyard.
#[test]
fn recall_returns_one_card_per_discard() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].hand.clear();
    g.add_card_to_hand(0, catalog::forest());
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    let mut ctx = EffectContext::for_ability(src, 0, None);
    ctx.x_value = 1;
    g.resolve_effect(&catalog::recall().effect, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), 1, "one discarded, one returned");
}

/// Ogre-Head Helm (2022 ruling): on the equipped creature's trigger, "sacrifice
/// it" is the creature, not the Helm.
#[test]
fn ogre_head_helm_sacrifices_the_equipped_creature() {
    let mut g = pod(2);
    let helm = g.add_card_to_battlefield(0, catalog::ogre_head_helm());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(helm).unwrap().attached_to = Some(bear);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let body = catalog::ogre_head_helm().equipped_bonus.unwrap().triggered_abilities[0].effect.clone();
    run_as(&mut g, helm, 0, &body);
    assert!(g.battlefield_find(bear).is_none(), "the creature went");
    assert!(g.battlefield_find(helm).is_some(), "the Helm stays");
}

/// Pain's Reward (ruling): bidding runs until everyone but the high bidder
/// declines — the opener may top the bid that topped theirs.
#[test]
fn pains_reward_opener_may_rebid() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::forest());
    }
    let (l0, l1) = (g.players[0].life, g.players[1].life);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Amount(3),
        DecisionAnswer::Amount(5),
        DecisionAnswer::Amount(7),
        DecisionAnswer::Amount(0),
    ]));
    run_as(&mut g, src, 0, &catalog::pains_reward().effect);
    assert_eq!((g.players[0].life, g.players[1].life), (l0 - 7, l1));
    assert_eq!(g.players[0].hand.len(), 4);
}

// ── ranks 17851-18650 (`modern_decks` forty-sixth) ──────────────────────────

/// Sunken Hope: "at the beginning of each player's upkeep, that player
/// returns a creature" — only the active player bounces.
#[test]
fn sunken_hope_bounces_only_the_active_players_creature() {
    let mut g = pod(3);
    let hope = g.add_card_to_battlefield(0, catalog::sunken_hope());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let body = catalog::sunken_hope().triggered_abilities[0].effect.clone();
    run_as(&mut g, hope, 0, &body);
    assert!(g.battlefield_find(mine).is_none(), "the active player's creature");
    assert!(g.battlefield_find(theirs).is_some(), "not another seat's");
}

/// Aurification: "Whenever a creature deals damage to you" — not when your
/// creature hits an opponent.
#[test]
fn aurification_hears_damage_to_you_only() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::aurification());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    run_as(&mut g, bear, 0, &Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(1)), amount: Value::Const(2) });
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::Gold), 0);
}

/// Traitor's Roar: "It deals damage equal to its power to its controller" —
/// the creature is the source (lifelink pays its controller back).
#[test]
fn traitors_roar_makes_the_creature_the_source() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hawk = g.add_card_to_battlefield(1, catalog::vampire_nighthawk());
    let life = g.players[1].life;
    run_targeted(&mut g, src, 0, &catalog::traitors_roar().effect, vec![Target::Permanent(hawk)]);
    assert_eq!(g.players[1].life, life, "lost 2, gained 2");
}

/// Census (forty-sixth): "target creature deals damage equal to its power"
/// — the creature is the source, so a lifelinker's controller gains it.
#[test]
fn creature_deals_its_power_spells_make_the_creature_the_source() {
    for (name, def, two_slots) in [
        ("Deadshot", catalog::deadshot(), true),
        ("Clear Shot", catalog::clear_shot(), true),
        ("Hunter's Edge", catalog::hunters_edge(), true),
        ("Repentance", catalog::repentance(), false),
    ] {
        let mut g = pod(2);
        let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let hawk = g.add_card_to_battlefield(0, catalog::vampire_nighthawk());
        let foe = g.add_card_to_battlefield(1, catalog::hill_giant());
        let life = g.players[0].life;
        let targets = if two_slots {
            vec![Target::Permanent(hawk), Target::Permanent(foe)]
        } else {
            vec![Target::Permanent(hawk)]
        };
        run_targeted(&mut g, src, 0, &def.effect, targets);
        assert!(g.players[0].life > life, "{name}: lifelink paid its controller");
    }
}

// ── Seat ranks 18651-19450 (the `modern_decks` forty-seventh run) ──

/// Death Pits of Rath: "Whenever a creature is dealt damage, destroy it" —
/// a damaged planeswalker survives.
#[test]
fn death_pits_of_rath_reads_creatures_only() {
    let mut g = pod(2);
    let pits = g.add_card_to_battlefield(0, catalog::death_pits_of_rath());
    let bear = g.add_card_to_battlefield(1, catalog::hill_giant());
    let walker = g.add_card_to_battlefield(1, catalog::liliana_of_the_veil());
    g.battlefield_find_mut(walker).unwrap().add_counters(CounterType::Loyalty, 3);
    for id in [bear, walker] {
        run_as(&mut g, pits, 0, &Effect::DealDamage { to: Selector::ExactObjects(vec![id]), amount: Value::Const(1) });
    }
    assert!(g.battlefield_find(bear).is_none(), "the creature is destroyed");
    assert!(g.battlefield_find(walker).is_some(), "the planeswalker isn't");
}

/// Bone Dancer / Corpse Dance: "the top creature card" of a graveyard is the
/// newest one (`Selector::TakeLast`), not the oldest.
#[test]
fn take_last_reads_the_top_of_a_graveyard() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let old = g.add_card_to_graveyard(1, catalog::hill_giant());
    let new = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let top = Selector::TakeLast {
        inner: std::sync::Arc::new(Selector::CardsInZone {
            who: PlayerRef::Seat(1),
            zone: crabomination::card::Zone::Graveyard,
            filter: crabomination::card::SelectionRequirement::Creature,
        }),
        count: std::sync::Arc::new(Value::ONE),
    };
    run_as(&mut g, src, 0, &Effect::Move { what: top, to: crabomination::effect::ZoneDest::Exile });
    assert!(g.exile.iter().any(|c| c.id == new), "the top card left");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == old));
}

/// Baru, Fist of Krosa (ruling): "The size of the Wurm token is determined
/// when the activated ability resolves" — a later land doesn't grow it.
#[test]
fn baru_wurm_size_is_locked_on_resolution() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let baru = g.add_card_to_battlefield(0, catalog::baru_fist_of_krosa());
    run_as(&mut g, baru, 0, &catalog::baru_fist_of_krosa().activated_abilities[0].effect);
    let wurm = g.battlefield.iter().find(|c| c.definition.name == "Wurm").map(|c| c.id).expect("a Wurm");
    g.add_card_to_battlefield(0, catalog::forest());
    let cp = g.computed_permanent(wurm).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3));
}

/// Chariot of the Sun: "has base toughness 1" — base power stays, so a
/// counter isn't counted twice.
#[test]
fn chariot_of_the_sun_sets_only_base_toughness() {
    let mut g = pod(2);
    let chariot = g.add_card_to_battlefield(0, catalog::chariot_of_the_sun());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let eff = catalog::chariot_of_the_sun().activated_abilities[0].effect.clone();
    run_targeted(&mut g, chariot, 0, &eff, vec![Target::Permanent(bear)]);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 2), "base 2/1 plus the counter");
}

/// Cabal Therapy (CR 201.4a): "choose a nonland card name" — naming a land
/// strips nothing.
#[test]
fn cabal_therapy_naming_a_land_discards_nothing() {
    let mut g = pod(2);
    g.add_card_to_hand(1, catalog::forest());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::NamedCard("Forest".into())]));
    run_targeted(&mut g, src, 0, &catalog::cabal_therapy().effect, vec![Target::Player(1)]);
    assert_eq!(g.players[1].hand.len(), 1);
}

// ── Seat ranks 19451-20250 (the `modern_decks` forty-seventh run, second band) ──

/// Glorious Enforcer: "if you have more life than an opponent" compares YOU
/// with each opponent — at three seats, two opponents apart in life don't
/// count when you're the lowest.
#[test]
fn glorious_enforcer_compares_your_life_at_three_seats() {
    for (lives, fires) in [([10, 20, 15], false), ([16, 20, 15], true)] {
        let mut g = pod(3);
        g.add_card_to_battlefield(0, catalog::glorious_enforcer());
        for (seat, life) in lives.into_iter().enumerate() {
            g.players[seat].life = life;
        }
        g.step = TurnStep::BeginCombat;
        g.fire_step_triggers(TurnStep::BeginCombat);
        assert_eq!(!g.stack.is_empty(), fires, "{lives:?}");
    }
}

/// Grim Feast: "a creature is put into an opponent's graveyard" — the owner's
/// graveyard (CR 404.2), not whoever controlled it.
#[test]
fn grim_feast_reads_the_owners_graveyard() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::grim_feast());
    // Our own creature dying under an opponent's control: no life.
    let ours = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.battlefield_find_mut(ours).unwrap().owner = 0;
    let life = g.players[0].life;
    destroy(&mut g, ours);
    assert_eq!(g.players[0].life, life);
    // An opponent's creature: gain its toughness.
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    destroy(&mut g, theirs);
    assert_eq!(g.players[0].life, life + 3);
}

// ── Seat ranks 21051-21850 (the `modern_decks` forty-ninth run) ──

/// Feint: "tap all creatures blocking target attacking creature" — a blocker
/// of a different attacker stays untapped.
#[test]
fn feint_taps_only_the_targets_blockers() {
    let mut g = pod(2);
    let (a1, a2) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    let (b1, b2) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a1, target: AttackTarget::Player(1) },
        Attack { attacker: a2, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, a1), (b2, a2)])).expect("blocks");
    run_targeted(&mut g, a1, 0, &catalog::feint().effect, vec![Target::Permanent(a1)]);
    assert!(g.battlefield_find(b1).unwrap().tapped, "a1's blocker taps");
    assert!(!g.battlefield_find(b2).unwrap().tapped, "a2's blocker doesn't");
}

/// Part Water: "X target creatures" — at X = 1 the second target gets nothing.
#[test]
fn part_water_caps_targets_at_x() {
    use crabomination::card::{Keyword, LandType};
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    let mut ctx = EffectContext::for_ability(a, 0, None);
    ctx.targets = vec![Target::Permanent(a), Target::Permanent(b)];
    ctx.x_value = 1;
    g.resolve_effect(&catalog::part_water().effect, &ctx).unwrap();
    let walks = |g: &GameState, id| g.computed_permanent(id).unwrap().keywords().contains(&Keyword::Landwalk(LandType::Island));
    assert!(walks(&g, a));
    assert!(!walks(&g, b), "only X targets");
}

/// Moonlight Bargain (CR 119.4): at exactly 2 life the first card can still be
/// bought.
#[test]
fn cr_119_4_moonlight_bargain_payable_at_exactly_two_life() {
    let mut g = pod(2);
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::forest());
    }
    g.players[0].life = 2;
    let hand = g.players[0].hand.len();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    run_as(&mut g, src, 0, &catalog::moonlight_bargain().effect);
    assert_eq!(g.players[0].life, 0, "paid the last 2 life");
    assert_eq!(g.players[0].hand.len(), hand + 1, "kept the card it paid for");
}

/// Moonstone Harbinger: "This ability triggers only once each turn" — gaining
/// and losing life in one turn pumps the Bats once.
#[test]
fn cr_603_3d_moonstone_harbinger_triggers_once_across_gain_and_loss() {
    let mut g = pod(2);
    let bat = ready(&mut g, 0, catalog::moonstone_harbinger());
    run_as(&mut g, bat, 0, &Effect::GainLife { who: Selector::You, amount: Value::ONE });
    run_as(&mut g, bat, 0, &Effect::LoseLife { who: Selector::You, amount: Value::ONE });
    assert_eq!(g.computed_permanent(bat).unwrap().power, 2, "+1/+0 once, not twice");
}

/// Myrkul, Lord of Bones: "you may exile it. If you do, create a token copy" —
/// the card goes to exile and an enchantment copy appears.
#[test]
fn myrkul_exiles_then_copies_as_an_enchantment() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::myrkul_lord_of_bones());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    destroy(&mut g, bear);
    assert!(g.players[0].graveyard.iter().all(|c| c.id != bear), "exiled");
    let tok = g.battlefield.iter().find(|c| c.is_token && c.definition.name == "Grizzly Bears").expect("copy");
    assert!(!g.computed_permanent(tok.id).unwrap().card_types().contains(&CardType::Creature));
}

/// Provoke: "That creature blocks this turn if able" — it must block whoever
/// attacks, not the Provoke card.
#[test]
fn provoke_makes_the_creature_block_this_turn() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(victim).unwrap().tapped = true;
    run_targeted(&mut g, src, 0, &catalog::provoke().effect, vec![Target::Permanent(victim)]);
    assert!(!g.battlefield_find(victim).unwrap().tapped, "untapped");
    assert!(g.computed_permanent(victim).unwrap().keywords().contains(&Keyword::MustBlock));
}

/// Pitchstone Wall: "If you do, return the discarded card from your graveyard
/// to your hand" — the discarded card, not the sacrificed Wall.
#[test]
fn pitchstone_wall_returns_the_discarded_card() {
    let mut g = pod(2);
    let wall = g.add_card_to_battlefield(0, catalog::pitchstone_wall());
    let card = g.add_card_to_hand(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    run_as(&mut g, wall, 0, &Effect::Discard { who: Selector::You, amount: Value::ONE, random: true });
    assert!(g.battlefield_find(wall).is_none(), "sacrificed");
    assert!(g.players[0].hand.iter().any(|c| c.id == card), "the discard came back");
}

/// Hornet Cannon: "Destroy that token at the beginning of the next end step" —
/// a delayed body has no `LastMoved`, so the token survived forever.
#[test]
fn hornet_cannon_destroys_its_hornet_at_end_step() {
    let mut g = pod(2);
    let cannon = g.add_card_to_battlefield(0, catalog::hornet_cannon());
    run_as(&mut g, cannon, 0, &catalog::hornet_cannon().activated_abilities[0].effect);
    assert_eq!(on_battlefield(&g, 0, "Hornet"), 1);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(on_battlefield(&g, 0, "Hornet"), 0);
}

/// Ordeal of Heliod: "When you sacrifice this Aura" — any sacrifice pays off
/// (2013-09-15 ruling), not only the third-counter one.
#[test]
fn ordeal_pays_off_when_sacrificed_any_way() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ordeal = g.add_card_to_battlefield(0, catalog::ordeal_of_heliod());
    g.battlefield_find_mut(ordeal).unwrap().attached_to = Some(bear);
    let life = g.players[0].life;
    run_as(&mut g, ordeal, 0, &Effect::SacrificeSelected { what: Selector::ExactObjects(vec![ordeal]) });
    assert!(g.battlefield_find(ordeal).is_none());
    assert_eq!(g.players[0].life, life + 10);
}

/// Rohgahh of Kher Keep: "tap Rohgahh and all creatures named Kobolds of Kher
/// Keep" — an opponent's Kobolds too (ruling).
#[test]
fn rohgahh_taps_every_kobolds_of_kher_keep() {
    let mut g = pod(2);
    let rohgahh = g.add_card_to_battlefield(0, catalog::rohgahh_of_kher_keep());
    let theirs = g.add_card_to_battlefield(1, catalog::kobolds_of_kher_keep());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    let upkeep = catalog::rohgahh_of_kher_keep().triggered_abilities[0].effect.clone();
    run_as(&mut g, rohgahh, 0, &upkeep);
    assert!(g.battlefield_find(theirs).unwrap().tapped);
}

/// Rhystic Lightning: "unless that player pays {2}" — a broke target takes one
/// 4-damage hit.
#[test]
fn rhystic_lightning_deals_four_unless_the_target_pays() {
    let mut g = pod(3);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[1].life;
    run_targeted(&mut g, src, 0, &catalog::rhystic_lightning().effect, vec![Target::Player(1)]);
    assert_eq!(g.players[1].life, life - 4);
}

/// Reaper of Night (CR 603.4): with three cards in the defender's hand the
/// flying trigger doesn't trigger at all.
#[test]
fn cr_603_4_reaper_of_night_needs_a_small_hand_to_trigger() {
    let mut g = pod(2);
    let reaper = ready(&mut g, 0, catalog::reaper_of_night());
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::forest());
    }
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: reaper, target: AttackTarget::Player(1) }]))
        .expect("attack");
    assert!(g.stack.is_empty(), "no trigger with three cards in hand");
}

/// Rest for the Weary: "if you had a land enter the battlefield under your
/// control this turn" — a land put onto the battlefield counts (2024-11-08).
#[test]
fn rest_for_the_weary_counts_a_land_put_onto_the_battlefield() {
    let mut g = pod(2);
    g.move_card_to_battlefield_for_test(0, catalog::forest());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[0].life;
    run_targeted(&mut g, src, 0, &catalog::rest_for_the_weary().effect, vec![Target::Player(0)]);
    assert_eq!(g.players[0].life, life + 8);
}

/// Ravenous Rotbelly: "sacrifice up to three Zombies" — itself included.
#[test]
fn ravenous_rotbelly_can_sacrifice_itself() {
    let mut g = pod(2);
    let rot = g.add_card_to_battlefield(0, catalog::ravenous_rotbelly());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let etb = catalog::ravenous_rotbelly().triggered_abilities[0].effect.clone();
    run_as(&mut g, rot, 0, &etb);
    assert!(g.battlefield_find(rot).is_none(), "the Rotbelly went");
    assert!(g.battlefield_find(victim).is_none(), "so the opponent sacrifices one");
}

// ── Seat ranks 21851-22650 (the `modern_decks` forty-ninth run, second band) ──

/// Sky Swallower: "gains control of all other permanents you control" — lands
/// too.
#[test]
fn sky_swallower_hands_over_lands_too() {
    let mut g = pod(2);
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let src = g.add_card_to_battlefield(0, catalog::sky_swallower());
    let etb = catalog::sky_swallower().triggered_abilities[0].effect.clone();
    run_targeted(&mut g, src, 0, &etb, vec![Target::Player(1)]);
    assert_eq!(g.battlefield_find(land).unwrap().controller, 1);
    assert_eq!(g.battlefield_find(src).unwrap().controller, 0, "not itself");
}

/// River Boa: "{G}: Regenerate this creature" — the printed keyword tag was
/// never read; it is an activated ability now.
#[test]
fn river_boa_regenerates() {
    let mut g = pod(2);
    let boa = ready(&mut g, 0, catalog::river_boa());
    g.players[0].mana_pool.add(Color::Green, 1);
    activate_x(&mut g, boa, 0, None).expect("{G}: regenerate");
    drain_stack(&mut g);
    destroy(&mut g, boa);
    assert!(g.battlefield_find(boa).is_some(), "regenerated");
}

/// Run Wild: the target gains trample and "{G}: Regenerate this creature".
#[test]
fn run_wild_grants_a_regeneration_ability() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    run_targeted(&mut g, bear, 0, &catalog::run_wild().effect, vec![Target::Permanent(bear)]);
    g.players[0].mana_pool.add(Color::Green, 1);
    activate_x(&mut g, bear, 0, None).expect("the granted {G}: regenerate");
    drain_stack(&mut g);
    destroy(&mut g, bear);
    assert!(g.battlefield_find(bear).is_some(), "regenerated");
}

/// Stangg: "Sacrifice Stangg when that token leaves the battlefield."
#[test]
fn stangg_goes_when_its_twin_does() {
    let mut g = pod(2);
    let stangg = g.add_card_to_battlefield(0, catalog::stangg());
    let etb = catalog::stangg().triggered_abilities[0].effect.clone();
    run_as(&mut g, stangg, 0, &etb);
    let twin = g.battlefield.iter().find(|c| c.definition.name == "Stangg Twin").expect("twin").id;
    destroy(&mut g, twin);
    assert!(g.battlefield_find(stangg).is_none(), "Stangg sacrificed");
}

/// Stonesplitter Bolt, bargained: "twice X damage" in one event — a 2X lethal
/// creature dies to it, and only one damage event is dealt.
#[test]
fn stonesplitter_bolt_bargained_is_one_double_hit() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::hill_giant());
    let mut ctx = EffectContext::for_ability(src, 0, None);
    ctx.targets = vec![Target::Permanent(victim)];
    ctx.x_value = 2;
    ctx.bargained = true;
    let ev = g.resolve_effect(&catalog::stonesplitter_bolt().effect, &ctx).unwrap();
    let hits = ev.iter().filter(|e| matches!(e, GameEvent::DamageDealt { .. })).count();
    assert_eq!(hits, 1, "one damage event");
    g.check_state_based_actions();
    assert!(g.battlefield_find(victim).is_none(), "4 damage to a 3/3");
}

/// Tangle Asp: "destroy that creature at end of combat" — the blocker dies,
/// read while combat still knows it.
#[test]
fn tangle_asp_destroys_its_blocker_at_end_of_combat() {
    let mut g = pod(2);
    let asp = ready(&mut g, 0, catalog::tangle_asp());
    // A 0/3 wall: both survive the damage step, so only the Asp kills it.
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    combat(&mut g, 0, 1, &[asp], vec![(wall, asp)]);
    assert!(g.battlefield_find(wall).is_some());
    g.step = TurnStep::EndCombat;
    g.fire_step_triggers(TurnStep::EndCombat);
    drain_stack(&mut g);
    assert!(g.battlefield_find(wall).is_none(), "the blocker died at end of combat");
}

/// Spiritualize: "whenever target creature deals damage, you gain that much
/// life" — the caster, even off an opponent's creature.
#[test]
fn spiritualize_pays_the_caster() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    run_targeted(&mut g, src, 0, &catalog::spiritualize().effect, vec![Target::Permanent(theirs)]);
    let (mine, opp) = (g.players[0].life, g.players[1].life);
    run_as(&mut g, theirs, 1, &Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(0)), amount: Value::Const(2) });
    assert_eq!(g.players[0].life, mine - 2 + 2, "the caster gains");
    assert_eq!(g.players[1].life, opp, "not the creature's controller");
}

/// Soul Rend: "if it's white" is checked on resolution — a nonwhite target is
/// legal, survives, and the delayed draw still comes.
#[test]
fn soul_rend_spares_a_nonwhite_target() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let white = g.add_card_to_battlefield(1, catalog::savannah_lions());
    run_targeted(&mut g, src, 0, &catalog::soul_rend().effect, vec![Target::Permanent(bear)]);
    assert!(g.battlefield_find(bear).is_some());
    run_targeted(&mut g, src, 0, &catalog::soul_rend().effect, vec![Target::Permanent(white)]);
    assert!(g.battlefield_find(white).is_none());
}

/// The Mirage-block "cast as though it had flash" Auras and enchantments all
/// have flash and the cleanup sacrifice.
#[test]
fn flash_auras_carry_flash_and_the_cleanup_sacrifice() {
    use crabomination::card::Keyword;
    for def in [
        catalog::spider_climb(),
        catalog::mystic_veil(),
        catalog::soar(),
        catalog::grave_servitude(),
        catalog::ward_of_lights(),
        catalog::parapet(),
        catalog::relic_ward(),
    ] {
        assert!(def.keywords.contains(&Keyword::Flash), "{}", def.name);
        assert!(
            def.triggered_abilities.iter().any(|t| matches!(t.effect, Effect::DelayUntil { .. })),
            "{}: cleanup sacrifice",
            def.name
        );
    }
}

/// The Filigree Sylex: "mana value equal to the number of oil counters" — a
/// charge counter doesn't count.
#[test]
fn filigree_sylex_counts_only_oil() {
    let mut g = pod(2);
    let sylex = g.add_card_to_battlefield(0, catalog::the_filigree_sylex());
    g.battlefield_find_mut(sylex).unwrap().add_counters(CounterType::Oil, 2);
    g.battlefield_find_mut(sylex).unwrap().add_counters(CounterType::Charge, 1);
    let two = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let three = g.add_card_to_battlefield(1, catalog::hill_giant());
    let eff = catalog::the_filigree_sylex().activated_abilities[1].effect.clone();
    run_as(&mut g, sylex, 0, &eff);
    assert!(g.battlefield_find(two).is_none(), "mana value 2 dies");
    assert!(g.battlefield_find(three).is_some(), "3 counters in all, but 2 oil");
}

/// Sunstreak Phoenix: day "as this creature enters" — no trigger on the stack.
#[test]
fn cr_614_12_sunstreak_phoenix_makes_it_day_as_it_enters() {
    let mut g = pod(2);
    g.move_card_to_battlefield_for_test(0, catalog::sunstreak_phoenix());
    assert!(g.stack.is_empty(), "no trigger");
    assert_eq!(g.day_night, Some(crabomination::game::types::DayNight::Day), "day already");
}

// ── Seat ranks 22651-23265 (the `modern_decks` forty-ninth run, last band) ──

/// Unstable Mutation: "at the beginning of the upkeep of enchanted creature's
/// controller" — not at every player's upkeep.
#[test]
fn unstable_mutation_rots_only_on_its_hosts_controllers_upkeep() {
    let mut g = pod(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::unstable_mutation());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    for active in [1, 2, 0] {
        g.active_player_idx = active;
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        drain_stack(&mut g);
    }
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::MinusOneMinusOne), 1);
}

/// Zoologist: a revealed creature card goes onto the battlefield; anything
/// else goes to the graveyard.
#[test]
fn zoologist_deploys_a_creature_and_bins_the_rest() {
    let mut g = pod(2);
    let zoo = ready(&mut g, 0, catalog::zoologist());
    let eff = catalog::zoologist().activated_abilities[0].effect.clone();
    g.add_card_to_library(0, catalog::grizzly_bears());
    run_as(&mut g, zoo, 0, &eff);
    assert_eq!(on_battlefield(&g, 0, "Grizzly Bears"), 1, "creature onto the battlefield");
    let forest = g.add_card_to_library(0, catalog::forest());
    run_as(&mut g, zoo, 0, &eff);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == forest), "a miss goes to the graveyard");
}

/// Zombie Trailblazer: "Tap an untapped Zombie you control" — alone, it taps
/// itself.
#[test]
fn zombie_trailblazer_can_tap_itself() {
    let mut g = pod(2);
    let z = ready(&mut g, 0, catalog::zombie_trailblazer());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: z,
        ability_index: 1,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("taps itself as the cost");
    assert!(g.battlefield_find(z).unwrap().tapped);
}

/// Wine of Blood and Iron: "Sacrifice this artifact" — not another copy.
#[test]
fn wine_of_blood_and_iron_sacrifices_itself_not_a_copy() {
    let mut g = pod(2);
    let other = g.add_card_to_battlefield(0, catalog::wine_of_blood_and_iron());
    let wine = g.add_card_to_battlefield(0, catalog::wine_of_blood_and_iron());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let eff = catalog::wine_of_blood_and_iron().activated_abilities[0].effect.clone();
    run_targeted(&mut g, wine, 0, &eff, vec![Target::Permanent(bear)]);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(wine).is_none());
    assert!(g.battlefield_find(other).is_some());
}

/// Vessel of Nascency: only a permanent card, and the pick is optional.
#[test]
fn vessel_of_nascency_skips_instants() {
    let mut g = pod(2);
    let vessel = g.add_card_to_battlefield(0, catalog::vessel_of_nascency());
    let bolt = g.add_card_to_library(0, catalog::shock());
    let eff = catalog::vessel_of_nascency().activated_abilities[0].effect.clone();
    run_as(&mut g, vessel, 0, &eff);
    assert!(g.players[0].hand.iter().all(|c| c.id != bolt), "an instant can't be taken");
}

/// Chained Throatseeker: "can't attack unless defending player is poisoned" —
/// CR 508.1a checks each defender, so at four seats it may swing only at the
/// poisoned opponent, not at whoever else sits beside them.
#[test]
fn cr_508_1a_chained_throatseeker_attacks_only_a_poisoned_defender() {
    let mut g = pod(4);
    let ts = ready(&mut g, 0, catalog::chained_throatseeker());
    g.players[2].poison_counters = 1;
    g.step = TurnStep::DeclareAttackers;
    let swing = |g: &mut GameState, seat| {
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: ts,
            target: AttackTarget::Player(seat),
        }]))
    };
    assert!(swing(&mut g, 1).is_err(), "seat 1 has no poison");
    assert!(swing(&mut g, 3).is_err(), "seat 3 has no poison");
    swing(&mut g, 2).expect("seat 2 is poisoned");
}

/// Falter: "Creatures without flying can't block this turn." A rules
/// modification, not locked in (CR 611.2c): a creature that gains flying
/// afterwards may block, one entering later without flying may not.
#[test]
fn cr_611_2c_falter_reads_flying_as_granted_after_it_resolves() {
    use crabomination::card::Keyword;
    use crabomination::effect::Duration;
    let mut g = pod(2);
    let spell = g.add_card_to_battlefield(0, catalog::falter());
    let a = ready(&mut g, 1, catalog::hill_giant());
    let b = ready(&mut g, 1, catalog::hill_giant());
    let falter = catalog::falter().effect.clone();
    run_as(&mut g, spell, 0, &falter);
    let cant_block = |g: &GameState, id| g.computed_permanent(id).is_some_and(|c| c.keywords().contains(&Keyword::CantBlock));
    assert!(cant_block(&g, a) && cant_block(&g, b));
    run_as(&mut g, a, 1, &Effect::GrantKeyword {
        what: Selector::ExactObjects(vec![a]),
        keyword: Keyword::Flying,
        duration: Duration::EndOfTurn,
    });
    assert!(!cant_block(&g, a), "a creature given flying later may block");
    assert!(cant_block(&g, b));
    let late = ready(&mut g, 1, catalog::hill_giant());
    assert!(cant_block(&g, late), "a later arrival without flying is caught");
}

/// Lamplight Phoenix ruling: "You can't exile Lamplight Phoenix from your
/// graveyard to pay the collect evidence cost" — a Bear (2) plus the Phoenix
/// (3) is not evidence 4.
#[test]
fn lamplight_phoenix_cant_collect_itself_as_evidence() {
    let mut g = pod(2);
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let phoenix = g.add_card_to_graveyard(0, catalog::lamplight_phoenix());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let trig = catalog::lamplight_phoenix().triggered_abilities[0].effect.clone();
    let ctx = EffectContext::for_trigger(phoenix, 0, None, 0);
    g.resolve_effect(&trig, &ctx).unwrap();
    drain_stack(&mut g);
    assert!(g.battlefield_find(phoenix).is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == phoenix));
    assert!(g.exile.is_empty());
}

/// Mad Dog: "if this creature didn't attack or come under your control this
/// turn, sacrifice it" — not on the turn it was cast. Bug fix: a Dog stolen
/// this turn (it didn't *enter* this turn) was sacrificed.
#[test]
fn mad_dog_survives_the_turn_it_arrives() {
    use crabomination::effect::Duration;
    let mut g = pod(2);
    let dog = g.add_card_to_battlefield(0, catalog::mad_dog());
    let old = g.add_card_to_battlefield(0, catalog::mad_dog());
    g.clear_sickness(old);
    let theirs = g.add_card_to_battlefield(1, catalog::mad_dog());
    g.clear_sickness(theirs);
    let steal = Effect::GainControl { what: Selector::Target(0), to: None, duration: Duration::Permanent };
    let ctx = EffectContext::for_spell(0, Some(crabomination::game::types::Target::Permanent(theirs)), 0, 0);
    g.resolve_effect(&steal, &ctx).expect("steal");
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(dog).is_some(), "came under your control this turn");
    assert!(g.battlefield_find(theirs).is_some(), "so did the stolen one");
    assert!(g.battlefield_find(old).is_none(), "an old Dog that didn't attack goes");
}

/// Mechan Shieldmate: attacks as though it lacked defender once an artifact
/// entered under your control this turn.
#[test]
fn mechan_shieldmate_attacks_after_an_artifact_enters() {
    let mut g = pod(2);
    let sm = ready(&mut g, 0, catalog::mechan_shieldmate());
    g.step = TurnStep::DeclareAttackers;
    let atk = |g: &mut GameState| {
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: sm, target: AttackTarget::Player(1) }]))
    };
    assert!(atk(&mut g).is_err(), "defender with no artifact entered");
    g.step = TurnStep::PreCombatMain;
    g.move_card_to_battlefield_for_test(0, catalog::sol_ring());
    drain_stack(&mut g);
    g.step = TurnStep::DeclareAttackers;
    atk(&mut g).expect("an artifact entered this turn");
}

/// Magus of the Bridge ruling: what matters is the graveyard the creature goes
/// to, not who controlled it — an opponent's creature you stole dies into
/// their graveyard, so the Magus is exiled and no Zombie is made.
#[test]
fn magus_of_the_bridge_reads_the_graveyard_not_the_controller() {
    let mut g = pod(2);
    let magus = g.add_card_to_battlefield(0, catalog::magus_of_the_bridge());
    let stolen = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().owner = 1;
    destroy(&mut g, stolen);
    assert!(g.battlefield_find(magus).is_none(), "exiled");
    assert_eq!(on_battlefield(&g, 0, "Zombie"), 0);
}

/// Junk Golem: "sacrifice it unless you remove a +1/+1 counter" is a choice;
/// the headless default keeps the Golem.
#[test]
fn junk_golem_keeps_itself_by_default_and_may_be_sacrificed() {
    for (answer, kept) in [(None, true), (Some(true), false)] {
        let mut g = pod(2);
        let golem = g.add_card_to_battlefield(0, catalog::junk_golem());
        g.battlefield_find_mut(golem).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
        if let Some(a) = answer {
            g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(a)]));
        }
        let trig = catalog::junk_golem().triggered_abilities[0].effect.clone();
        run_as(&mut g, golem, 0, &trig);
        assert_eq!(g.battlefield_find(golem).is_some(), kept, "{answer:?}");
        if kept {
            assert_eq!(g.battlefield_find(golem).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
        }
    }
}

/// Iname as One: "you may exile it. If you do, return target Spirit permanent
/// card" — no exile (Iname already gone), no return.
#[test]
fn iname_as_one_returns_a_spirit_only_if_it_exiled_itself() {
    use crabomination::game::types::Target;
    for iname_present in [true, false] {
        let mut g = pod(2);
        let spirit = g.add_card_to_graveyard(0, catalog::kami_of_the_hunt());
        let iname = g.add_card_to_graveyard(0, catalog::iname_as_one());
        if !iname_present {
            g.players[0].graveyard.retain(|c| c.id != iname);
        }
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        let trig = catalog::iname_as_one().triggered_abilities[1].effect.clone();
        let ctx = EffectContext::for_trigger(iname, 0, Some(Target::Permanent(spirit)), 0);
        let _ = g.resolve_effect(&trig, &ctx);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(spirit).is_some(), iname_present, "{iname_present}");
    }
}

/// Wormfang Newt: "exile a land you control" — the controller picks (the
/// engine took the first in zone order); the Crab's pick is an opponent's.
#[test]
fn wormfang_newt_exiles_the_land_you_pick() {
    let mut g = pod(2);
    let first = g.add_card_to_battlefield(0, catalog::forest());
    let second = g.add_card_to_battlefield(0, catalog::island());
    let newt = g.add_card_to_battlefield(0, catalog::wormfang_newt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![second])]));
    let etb = catalog::wormfang_newt().triggered_abilities[0].effect.clone();
    run_as(&mut g, newt, 0, &etb);
    assert!(g.battlefield_find(first).is_some());
    assert!(g.battlefield_find(second).is_none(), "the picked land is exiled");
    destroy(&mut g, newt);
    assert!(g.battlefield_find(second).is_some(), "and returns when the Newt leaves");
}

/// Planeswalker's Mischief: an uncast stolen card returns to its owner's hand
/// at the next end step (the delayed body read an empty `LastMoved`, and the
/// exile recorded none).
#[test]
fn planeswalkers_mischief_returns_the_uncast_card() {
    let mut g = pod(2);
    let src = g.add_card_to_battlefield(0, catalog::planeswalkers_mischief());
    let shock = g.add_card_to_hand(1, catalog::shock());
    let eff = catalog::planeswalkers_mischief().activated_abilities[0].effect.clone();
    run_targeted(&mut g, src, 0, &eff, vec![Target::Player(1)]);
    assert!(g.exile.iter().any(|c| c.id == shock), "stolen into exile");
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == shock), "back to its owner's hand");
}

/// Top `n` of seat 0's library, top first (`add_card_to_library` bottoms).
fn stack_library(g: &mut GameState, n: usize) -> Vec<CardId> {
    (0..n).map(|_| g.add_card_to_library(0, catalog::grizzly_bears())).collect()
}

/// Ral's Outburst: "Put one of them into your hand and the other into your
/// graveyard" — the engine kept the pick on top of the library.
#[test]
fn rals_outburst_puts_one_of_the_two_into_your_hand() {
    let mut g = pod(2);
    let lib = stack_library(&mut g, 3);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let Effect::Seq(steps) = catalog::rals_outburst().effect else { panic!("a Seq") };
    run_as(&mut g, src, 0, &steps[1]);
    let in_hand = |g: &GameState, id| g.players[0].hand.iter().any(|c| c.id == id);
    let in_yard = |g: &GameState, id| g.players[0].graveyard.iter().any(|c| c.id == id);
    assert!(lib[..2].iter().filter(|&&id| in_hand(&g, id)).count() == 1, "one to hand");
    assert!(lib[..2].iter().filter(|&&id| in_yard(&g, id)).count() == 1, "the other to the graveyard");
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(lib[2]), "the third stays on top");
}

/// Warlock Class level 2: "Put one of them into your hand and the rest into
/// your graveyard" (was kept on top of the library).
#[test]
fn warlock_class_level_two_puts_one_into_your_hand() {
    let mut g = pod(2);
    let lib = stack_library(&mut g, 4);
    let wc = g.add_card_to_battlefield(0, catalog::warlock_class());
    let eff = catalog::warlock_class().triggered_abilities[1].effect.clone();
    run_as(&mut g, wc, 0, &eff);
    assert_eq!(lib[..3].iter().filter(|&&id| g.players[0].hand.iter().any(|c| c.id == id)).count(), 1);
    assert_eq!(lib[..3].iter().filter(|&&id| g.players[0].graveyard.iter().any(|c| c.id == id)).count(), 2);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(lib[3]));
}

/// Sage of Days / Gurmag Nightwatch: "You MAY put one of those cards back on
/// top"; Nael's dig keeps "up to one" — a prompting seat's empty pick keeps none.
#[test]
fn a_keep_one_on_top_dig_with_up_to_may_keep_none() {
    for def in [catalog::sage_of_days, catalog::gurmag_nightwatch] {
        let mut g = pod(2);
        let lib = stack_library(&mut g, 4);
        let src = g.add_card_to_battlefield(0, def());
        g.players[0].wants_ui = true;
        g.fire_self_etb_triggers(src, 0);
        g.resolve_top_of_stack().expect("dig");
        assert!(g.pending_decision.is_some(), "the seat picks");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Search(None))).expect("keep none");
        for &id in &lib[..3] {
            assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "all three milled");
        }
        assert_eq!(g.players[0].library.first().map(|c| c.id), Some(lib[3]));
    }
}

/// "You choose a card" (the forty-ninth's class): Humiliate's "put a +1/+1
/// counter on a creature you control" goes on the creature the caster picks,
/// not the first in zone order.
#[test]
fn humiliate_counters_the_creature_you_choose() {
    let mut g = pod(2);
    let first = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let second = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![second])]));
    let Effect::Seq(steps) = catalog::humiliate().effect else { panic!("a Seq") };
    run_as(&mut g, first, 0, &steps[1]);
    let plus = |g: &GameState, id| g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!((plus(&g, first), plus(&g, second)), (0, 1));
}

/// Torrent Sculptor: "exile an instant or sorcery card from your graveyard.
/// Put … counters equal to half that card's mana value" — the counters read
/// the card you chose.
#[test]
fn torrent_sculptor_counts_the_card_you_choose() {
    let mut g = pod(2);
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let big = g.add_card_to_graveyard(0, catalog::wrath_of_god());
    let ts = g.add_card_to_battlefield(0, catalog::torrent_sculptor());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![big])]));
    let etb = catalog::torrent_sculptor().triggered_abilities[0].effect.clone();
    run_as(&mut g, ts, 0, &etb);
    assert!(g.exile.iter().any(|c| c.id == big), "the pick is exiled");
    assert_eq!(g.battlefield_find(ts).unwrap().counter_count(CounterType::PlusOnePlusOne), 2, "ceil(4 / 2)");
}

/// Aegis Sculptor: "you may exile two cards from your graveyard. If you do,
/// put a +1/+1 counter" — with one card there is no "you do" (it grew anyway).
#[test]
fn aegis_sculptor_needs_two_cards_to_grow() {
    let mut g = pod(2);
    let one = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let a = g.add_card_to_battlefield(0, catalog::aegis_sculptor());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let up = catalog::aegis_sculptor().triggered_abilities[0].effect.clone();
    run_as(&mut g, a, 0, &up);
    assert_eq!(g.battlefield_find(a).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == one), "nothing exiled");
    let keep = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let other = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![one, other])]));
    run_as(&mut g, a, 0, &up);
    assert_eq!(g.battlefield_find(a).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == keep), "the unpicked card stays");
}

/// Shimian Specter: "You choose a nonland card from it" — every copy of the
/// chosen name leaves (the engine took the priciest).
#[test]
fn shimian_specter_exiles_the_name_you_choose() {
    let mut g = pod(2);
    let cheap = g.add_card_to_hand(1, catalog::lightning_bolt());
    let pricey = g.add_card_to_hand(1, catalog::wrath_of_god());
    let twin = g.add_card_to_library(1, catalog::lightning_bolt());
    let s = ready(&mut g, 0, catalog::shimian_specter());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![cheap])]));
    swing(&mut g, 0, &[(s, 1)]);
    let gone = |g: &GameState, id| g.exile.iter().any(|c| c.id == id);
    assert!(gone(&g, cheap) && gone(&g, twin), "every Lightning Bolt exiled");
    assert!(!gone(&g, pricey), "the unchosen name stays");
}

/// Vannifar, Evolved Enigma: "cloak a card from your hand" — your pick (the
/// engine cloaked the first card in hand).
#[test]
fn vannifar_cloaks_the_card_you_choose() {
    let mut g = pod(2);
    let first = g.add_card_to_hand(0, catalog::grizzly_bears());
    let pick = g.add_card_to_hand(0, catalog::lightning_bolt());
    let v = g.add_card_to_battlefield(0, catalog::vannifar_evolved_enigma());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![pick])]));
    let Effect::ChooseMode(modes) = catalog::vannifar_evolved_enigma().triggered_abilities[0].effect.clone() else {
        panic!("modal")
    };
    run_as(&mut g, v, 0, &modes[0]);
    assert!(g.battlefield_find(pick).is_some_and(|c| c.face_down), "the pick is cloaked");
    assert!(g.players[0].hand.iter().any(|c| c.id == first));
}

/// Thelon of Havenwood: "Each Fungus creature gets +1/+1 for each spore
/// counter on it" — an opponent's Fungus too (it pumped only Thelon's side).
#[test]
fn thelon_pumps_every_players_fungus() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thelon_of_havenwood());
    let theirs = ready(&mut g, 1, catalog::myconid_spore_tender());
    g.battlefield_find_mut(theirs).unwrap().add_counters(CounterType::Spore, 2);
    let c = g.computed_permanent(theirs).unwrap();
    assert_eq!((c.power, c.toughness), (6, 3), "4/1 + two spore counters");
}
