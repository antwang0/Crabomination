//! Filed OPEN rows closed by the sixtieth Commander run: "if you do" / "you
//! may" gates that ran unconditionally (Break the Spell, Undercity Scavenger,
//! Oildeep Gearhulk, Call to the Kindred), "your choice of" grants that were
//! fixed (Apostle's Blessing), a resolution-time pick written
//! as a target (Living Twister), the owner's upkeep (Phytotitan), flanking
//! (Knight of Valor), and "put into YOUR graveyard" counted by owner (Fresh
//! Meat, Asmira, Urborg Justice).

use crabomination::card::{CounterType, Keyword, SelectionRequirement};
use crabomination::catalog;
use crabomination::decision::{AutoDecider, Decider, DeciderKind, Decision, DecisionAnswer};
use crabomination::effect::Effect;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{DelayedKind, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Says `yes` to every may, picks option `pick` from every ballot.
struct Answer {
    yes: bool,
    pick: usize,
}
impl Decider for Answer {
    fn decide(&mut self, d: &Decision) -> DecisionAnswer {
        match d {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(self.yes),
            Decision::ChooseOption { .. } => DecisionAnswer::Amount(self.pick as u32),
            _ => AutoDecider.decide(d),
        }
    }
    fn kind(&self) -> DeciderKind {
        DeciderKind::Scripted { answers: vec![], asked: vec![] }
    }
}

fn game(yes: bool, pick: usize) -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..2 {
        for _ in 0..8 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.decider = Box::new(Answer { yes, pick });
    g
}

fn resolve(g: &mut GameState, effect: &Effect, ctx: &EffectContext) {
    let events = g.resolve_effect(effect, ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

/// Break the Spell draws only if a permanent you controlled or a token was
/// destroyed *this way*: an opponent's enchantment draws nothing, and an
/// indestructible one of yours (it survives) draws nothing either.
#[test]
fn break_the_spell_draws_off_what_was_destroyed() {
    let spell = catalog::break_the_spell().effect;
    let cast = |g: &mut GameState, id| resolve(g, &spell, &EffectContext::for_spell(0, Some(Target::Permanent(id)), 0, 0));
    let mut g = game(true, 0);
    let mine = g.add_card_to_battlefield(0, catalog::pacifism());
    let theirs = g.add_card_to_battlefield(1, catalog::pacifism());
    let god = g.add_card_to_battlefield(0, catalog::heliod_god_of_the_sun());
    let hand = g.players[0].hand.len();
    cast(&mut g, theirs);
    assert!(!g.battlefield.iter().any(|c| c.id == theirs));
    assert_eq!(g.players[0].hand.len(), hand, "an opponent's nontoken enchantment draws nothing");
    cast(&mut g, god);
    assert!(g.battlefield.iter().any(|c| c.id == god), "indestructible");
    assert_eq!(g.players[0].hand.len(), hand, "nothing was destroyed this way");
    cast(&mut g, mine);
    assert_eq!(g.players[0].hand.len(), hand + 1, "a permanent you controlled was destroyed");
}

/// Undercity Scavenger: "you may sacrifice another creature. If you do, …" —
/// alone on the battlefield it gets nothing; with a creature to give, it does.
#[test]
fn undercity_scavenger_grows_only_off_a_sacrifice() {
    let etb = catalog::undercity_scavenger().triggered_abilities[0].effect.clone();
    let mut g = game(true, 0);
    let ogre = g.add_card_to_battlefield(0, catalog::undercity_scavenger());
    resolve(&mut g, &etb, &EffectContext::for_ability(ogre, 0, None));
    let counters = |g: &GameState| g.battlefield.iter().find(|c| c.id == ogre).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(counters(&g), 0, "no other creature, no sacrifice, no counters");
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    resolve(&mut g, &etb, &EffectContext::for_ability(ogre, 0, None));
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "the bear was sacrificed");
    assert_eq!(counters(&g), 2);
}

/// Oildeep Gearhulk: "If you do, that player discards that card, then draws"
/// — an empty hand has nothing to choose, so the player draws nothing.
#[test]
fn oildeep_gearhulk_draws_only_after_a_discard() {
    let etb = catalog::oildeep_gearhulk().triggered_abilities[0].effect.clone();
    let mut g = game(true, 0);
    let hulk = g.add_card_to_battlefield(0, catalog::oildeep_gearhulk());
    assert!(g.players[1].hand.is_empty());
    resolve(&mut g, &etb, &EffectContext::for_ability(hulk, 0, Some(Target::Player(1))));
    assert!(g.players[1].hand.is_empty(), "no card chosen, no draw");
    g.add_card_to_hand(1, catalog::grizzly_bears());
    resolve(&mut g, &etb, &EffectContext::for_ability(hulk, 0, Some(Target::Player(1))));
    assert_eq!(g.players[1].hand.len(), 1, "the bear is discarded, a card drawn");
    assert!(g.players[1].graveyard.iter().any(|c| c.definition.name == "Grizzly Bears"));
}

/// Call to the Kindred: "you may look at the top five" — declining leaves the
/// library untouched (a forced look sent all five to the bottom).
#[test]
fn call_to_the_kindred_look_is_optional() {
    let upkeep = catalog::call_to_the_kindred().triggered_abilities[0].effect.clone();
    let mut g = game(false, 0);
    let aura = g.add_card_to_battlefield(0, catalog::call_to_the_kindred());
    g.add_card_to_library(0, catalog::grizzly_bears());
    let top: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    resolve(&mut g, &upkeep, &EffectContext::for_ability(aura, 0, None));
    let after: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    assert_eq!(top, after);
}

/// Apostle's Blessing: "protection from artifacts or from the color of your
/// choice" — the artifacts option is offered and granted.
#[test]
fn apostles_blessing_offers_protection_from_artifacts() {
    let mut g = game(true, 1);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    resolve(&mut g, &catalog::apostles_blessing().effect, &EffectContext::for_spell(0, Some(Target::Permanent(bear)), 0, 0));
    let kw = Keyword::ProtectionFromMatching(std::sync::Arc::new(SelectionRequirement::Artifact));
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&kw));
}

/// Living Twister: "Return a tapped land you control" is chosen on
/// resolution — the ability activates with no target.
#[test]
fn living_twister_returns_a_land_chosen_on_resolution() {
    let mut g = game(true, 0);
    let twister = g.add_card_to_battlefield(0, catalog::living_twister());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.battlefield.iter_mut().find(|c| c.id == land).unwrap().tapped = true;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility { card_id: twister, ability_index: 1, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("no target to choose");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == land));
}

/// Phytotitan returns "at the beginning of their next upkeep" — its owner's,
/// even when another player controlled it as it died.
#[test]
fn phytotitan_returns_on_its_owners_upkeep() {
    let dies = catalog::phytotitan().triggered_abilities[0].effect.clone();
    let mut g = game(true, 0);
    let titan = g.add_card_to_graveyard(0, catalog::phytotitan());
    resolve(&mut g, &dies, &EffectContext::for_ability(titan, 1, None));
    let kinds: Vec<_> = g.delayed_triggers.iter().map(|d| (d.controller, d.kind.clone())).collect();
    assert!(matches!(kinds[..], [(0, DelayedKind::YourNextUpkeep)]), "{kinds:?}");
}

/// Knight of Valor's {1}{W}: "each creature *without flanking* blocking this
/// creature gets -1/-1".
#[test]
fn knight_of_valor_spares_flanking_blockers() {
    let mut g = game(true, 0);
    let knight = g.add_card_to_battlefield(0, catalog::knight_of_valor());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let flanker = g.add_card_to_battlefield(1, catalog::knight_of_valor());
    g.set_block_map([(bear, knight), (flanker, knight)]);
    g.players[0].mana_pool.add(Color::White, 2);
    g.perform_action(GameAction::ActivateAbility { card_id: knight, ability_index: 0, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 1);
    assert_eq!(g.computed_permanent(flanker).unwrap().power, 2);
}

/// CR 205.1b — "becomes a blue Serpent with base power and toughness 5/5":
/// a new creature type replaces the old ones (Serpentine Ambush, Startling
/// Development; Mordenkainen's Polymorph already did).
#[test]
fn cr_205_1b_becoming_a_serpent_loses_the_old_creature_types() {
    use crabomination::card::CreatureType;
    for (spell, size) in [(catalog::serpentine_ambush(), 5), (catalog::startling_development(), 4)] {
        let mut g = game(true, 0);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        resolve(&mut g, &spell.effect, &EffectContext::for_spell(0, Some(Target::Permanent(bear)), 0, 0));
        let cp = g.computed_permanent(bear).unwrap();
        assert_eq!((cp.power, cp.toughness), (size, size), "{}", spell.name);
        assert!(cp.subtypes().creature_types.contains(&CreatureType::Serpent), "{}", spell.name);
        assert!(!cp.subtypes().creature_types.contains(&CreatureType::Bear), "{}", spell.name);
    }
}

/// Zealot il-Vec: "prevent all combat damage this creature would deal this
/// turn" — its noncombat damage still lands.
#[test]
fn zealot_il_vec_prevents_only_its_combat_damage() {
    let trigger = catalog::zealot_il_vec().triggered_abilities[0].effect.clone();
    let mut g = game(true, 0);
    let zealot = g.add_card_to_battlefield(0, catalog::zealot_il_vec());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ogre = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    resolve(&mut g, &trigger, &EffectContext::for_ability(zealot, 0, Some(Target::Permanent(bear))));
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap().damage, 1);
    // A later noncombat ping from the Zealot isn't prevented.
    let ping = Effect::DealDamage { to: crabomination::effect::Selector::Target(0), amount: crabomination::effect::Value::ONE };
    resolve(&mut g, &ping, &EffectContext::for_ability(zealot, 0, Some(Target::Permanent(ogre))));
    assert_eq!(g.battlefield.iter().find(|c| c.id == ogre).unwrap().damage, 1);
}

/// Bucolic Ranch's {3},{T}: a non-Mount top card stays on top unless you
/// choose to bottom it.
#[test]
fn bucolic_ranch_bottoming_is_a_may() {
    let mut g = game(false, 0);
    let ranch = g.add_card_to_battlefield(0, catalog::bucolic_ranch());
    let top = g.players[0].library.first().map(|c| c.id);
    g.players[0].mana_pool.add(Color::Blue, 3);
    g.perform_action(GameAction::ActivateAbility { card_id: ranch, ability_index: 2, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.first().map(|c| c.id), top);
}

/// Traumatic Revelation: "You may choose a creature or battle card from it.
/// If you don't, incubate 3." — declining with a creature in their hand
/// incubates and discards nothing.
#[test]
fn traumatic_revelation_can_decline_the_pick_for_an_incubator() {
    let mut g = game(false, 0);
    g.add_card_to_hand(1, catalog::grizzly_bears());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Discard(vec![])]));
    resolve(&mut g, &catalog::traumatic_revelation().effect, &EffectContext::for_spell(0, Some(Target::Player(1)), 0, 0));
    assert_eq!(g.players[1].hand.len(), 1, "nothing discarded");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Incubator"));
}

/// Fertile Thicket: "you may look at the top five" — declining leaves them.
#[test]
fn fertile_thicket_look_is_optional() {
    let etb = catalog::fertile_thicket().triggered_abilities[0].effect.clone();
    let mut g = game(false, 0);
    let land = g.add_card_to_battlefield(0, catalog::fertile_thicket());
    let before: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    resolve(&mut g, &etb, &EffectContext::for_ability(land, 0, None));
    assert_eq!(before, g.players[0].library.iter().map(|c| c.id).collect::<Vec<_>>());
}

/// Lightning Diadem's ETB "deals 2 damage to any target" lands when the
/// trigger is put on the stack the engine's way.
#[test]
fn lightning_diadem_etb_deals_its_two_damage() {
    let mut g = game(true, 0);
    g.players[0].hostile_player_targets = true;
    let diadem = g.add_card_to_battlefield(0, catalog::lightning_diadem());
    g.fire_self_etb_triggers(diadem, 0);
    drain_stack(&mut g);
    let dealt = (20 - g.players[1].life) + (20 - g.players[0].life)
        + g.battlefield.iter().map(|c| c.damage as i32).sum::<i32>();
    assert_eq!(dealt, 2);
}

/// "For each creature put into YOUR graveyard from the battlefield this turn"
/// counts by owner, not by who controlled it as it died (Fresh Meat; Asmira
/// and Urborg Justice read the same value).
#[test]
fn fresh_meat_counts_creatures_you_own_that_died() {
    let mut g = game(true, 0);
    // Two of yours die under their control, one of theirs under yours.
    let lent: Vec<_> = (0..2).map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears())).collect();
    let stolen = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for &id in &lent {
        g.battlefield.iter_mut().find(|c| c.id == id).unwrap().owner = 0;
    }
    g.battlefield.iter_mut().find(|c| c.id == stolen).unwrap().owner = 1;
    let mut evs = Vec::new();
    for id in lent.into_iter().chain([stolen]) {
        g.destroy_permanent(id, false, &mut evs);
    }
    drain_stack(&mut g);
    resolve(&mut g, &catalog::fresh_meat().effect, &EffectContext::for_spell(0, None, 0, 0));
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Beast").count(), 2);
}

/// "When this enters, return a red or green creature you control to its
/// owner's hand" is chosen on resolution (no target to lose in response):
/// with only itself left, Horned Kavu returns itself. Lava Zombie and Natural
/// Emergence share the shape; Rescuer Sphinx's "you may return" too.
#[test]
fn horned_kavu_returns_a_creature_chosen_on_resolution() {
    let etb = catalog::horned_kavu().triggered_abilities[0].effect.clone();
    let mut g = game(true, 0);
    let kavu = g.add_card_to_battlefield(0, catalog::horned_kavu());
    resolve(&mut g, &etb, &EffectContext::for_ability(kavu, 0, None));
    assert!(g.players[0].hand.iter().any(|c| c.id == kavu));
}

/// Rescuer Sphinx: "you may return a nonland permanent you control. If you
/// do, it enters with a +1/+1 counter" — nothing to return, no counter.
#[test]
fn rescuer_sphinx_counter_needs_a_return() {
    let etb = catalog::rescuer_sphinx().triggered_abilities[0].effect.clone();
    let mut g = game(true, 0);
    let sphinx = g.add_card_to_battlefield(0, catalog::rescuer_sphinx());
    let counters = |g: &GameState| g.battlefield.iter().find(|c| c.id == sphinx).unwrap().counter_count(CounterType::PlusOnePlusOne);
    resolve(&mut g, &etb, &EffectContext::for_ability(sphinx, 0, None));
    assert_eq!(counters(&g), 0);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    resolve(&mut g, &etb, &EffectContext::for_ability(sphinx, 0, None));
    assert!(g.players[0].hand.iter().any(|c| c.id == bear));
    assert_eq!(counters(&g), 1);
}

/// Sneaky Snacker: "When you draw your third card in a turn, return this card
/// from your graveyard" — the third draw returns it; a fourth draw doesn't
/// (it was "drew at least three", once a turn).
#[test]
fn sneaky_snacker_returns_on_the_third_draw_only() {
    let draw = |g: &mut GameState, n| {
        let e = Effect::Draw { who: crabomination::effect::Selector::You, amount: crabomination::effect::Value::Const(n) };
        resolve(g, &e, &EffectContext::for_spell(0, None, 0, 0));
    };
    let mut g = game(true, 0);
    let snacker = g.add_card_to_graveyard(0, catalog::sneaky_snacker());
    draw(&mut g, 2);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == snacker), "two draws");
    draw(&mut g, 1);
    assert!(g.battlefield.iter().any(|c| c.id == snacker), "the third draw returns it");
    let mut g = game(true, 0);
    draw(&mut g, 3);
    let snacker = g.add_card_to_graveyard(0, catalog::sneaky_snacker());
    draw(&mut g, 1);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == snacker), "the fourth draw doesn't");
}

/// "Whenever you draw your Nth card each turn" fires when a multi-card draw
/// passes through the Nth card — the filters read the post-batch count. Now
/// keyed off the drawn card's ordinal (`NthCardDrawnThisTurn` /
/// `FirstCardDrawnThisTurn`): Mischievous Mystic, Tamiyo, Keranos.
#[test]
fn nth_card_triggers_fire_inside_multi_card_draws() {
    let draw = |g: &mut GameState, who: usize, n| {
        let e = Effect::Draw { who: crabomination::effect::Selector::You, amount: crabomination::effect::Value::Const(n) };
        resolve(g, &e, &EffectContext::for_spell(who, None, 0, 0));
    };
    let faeries = |g: &GameState| g.battlefield.iter().filter(|c| c.definition.name == "Faerie").count();
    let mut g = game(true, 0);
    g.add_card_to_battlefield(0, catalog::mischievous_mystic());
    draw(&mut g, 0, 1);
    draw(&mut g, 0, 2); // cards two and three
    assert_eq!(faeries(&g), 1, "the second card was inside the draw-2");
    let mut g = game(true, 0);
    let tamiyo = g.add_card_to_battlefield(0, catalog::tamiyo_inquisitive_student());
    draw(&mut g, 0, 4);
    assert!(!g.battlefield.iter().any(|c| c.id == tamiyo && c.definition.name == "Tamiyo, Inquisitive Student"), "the third card flipped her");
    let mut g = game(true, 0);
    g.add_card_to_battlefield(0, catalog::keranos_god_of_storms());
    let hand = g.players[0].hand.len();
    draw(&mut g, 0, 3); // the first is an Island: draw another
    assert_eq!(g.players[0].hand.len(), hand + 4);
}
