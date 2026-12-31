//! Commander: the From Cute to Brute Secret Lair deck (SLD, Esika, God of
//! the Tree, `decks::cmdr_esika`) — almost every card double-faced.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 20);
    }
    g.players[0].mana_pool.add_colorless(20);
}

fn cast(g: &mut GameState, id: CardId, target: Option<Target>) -> Result<(), String> {
    flood(g);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn activate(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> Result<(), String> {
    flood(g);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: None })
        .expect("loyalty");
    drain_stack(g);
}

fn on_board(g: &GameState, seat: usize, name: &str) -> Option<CardId> {
    g.battlefield.iter().find(|c| c.controller == seat && c.definition.name == name).map(|c| c.id)
}

fn count(g: &GameState, seat: usize, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).count()
}

fn untap(g: &mut GameState, id: CardId) {
    if let Some(c) = g.battlefield_find_mut(id) {
        c.tapped = false;
    }
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

fn library(g: &mut GameState, seat: usize, n: usize) {
    for _ in 0..n {
        g.add_card_to_library(seat, catalog::island());
    }
}

/// CR 712 — Treasure Map scries and collects landmark counters; the third
/// transforms it into Treasure Cove with three Treasures.
#[test]
fn treasure_map_finds_the_cove() {
    let mut g = main_phase();
    library(&mut g, 0, 5);
    let map = g.add_card_to_battlefield(0, catalog::treasure_map());
    for n in 1..=2 {
        activate(&mut g, map, 0, None).expect("{1}, {T}");
        untap(&mut g, map);
        assert_eq!(g.battlefield_find(map).unwrap().counter_count(CounterType::Landmark), n);
    }
    activate(&mut g, map, 0, None).expect("the third");
    let cove = g.battlefield_find(map).expect("still on the battlefield");
    assert_eq!(cove.definition.name, "Treasure Cove");
    assert_eq!(cove.counter_count(CounterType::Landmark), 0);
    assert_eq!(count(&g, 0, "Treasure"), 3);
}

/// Garruk Relentless fights down to two loyalty and transforms (CR 704 /
/// the state trigger).
#[test]
fn garruk_relentless_becomes_veil_cursed() {
    let mut g = main_phase();
    let garruk = g.add_card_to_battlefield(0, catalog::garruk_relentless());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    loyalty(&mut g, garruk, 0, Some(Target::Permanent(bear)));
    assert!(g.battlefield_find(bear).is_none(), "3 damage kills the bear");
    let cursed = g.battlefield_find(garruk).expect("survives on 1 loyalty");
    assert_eq!(cursed.definition.name, "Garruk, the Veil-Cursed");
}

/// Jace, Vryn's Prodigy loots and, with five cards in the graveyard, comes
/// back as Jace, Telepath Unbound (CR 701.27 — exiled and returned transformed).
#[test]
fn jace_flips_with_five_in_the_graveyard() {
    let mut g = main_phase();
    library(&mut g, 0, 3);
    for _ in 0..5 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    let jace = g.add_card_to_battlefield(0, catalog::jace_vryns_prodigy());
    g.clear_sickness(jace);
    activate(&mut g, jace, 0, None).expect("{T}: loot");
    let unbound = on_board(&g, 0, "Jace, Telepath Unbound").expect("the planeswalker side");
    assert_eq!(g.battlefield_find(unbound).unwrap().counter_count(CounterType::Loyalty), 5);
    // The +1's -2/-0 lasts until your next turn: through the opponent's.
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    library(&mut g, 1, 3);
    loyalty(&mut g, unbound, 0, Some(Target::Permanent(bear)));
    for _ in 0..40 {
        if g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain {
            break;
        }
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(g.active_player_idx, 1);
    assert_eq!(pt(&g, bear), (0, 2), "still shrunk on the opponent's turn");
}

/// CR 110.2a — "return him … transformed under his OWNER's control": a Jace
/// stolen by seat 1 and flipped by seat 1 comes back as seat 0's planeswalker
/// (`ExileSelfReturnTransformedToOwner`; it returned under the activator).
#[test]
fn a_stolen_jace_flips_home_to_its_owner() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 1;
    library(&mut g, 1, 3);
    for _ in 0..5 {
        g.add_card_to_graveyard(1, catalog::island());
    }
    let jace = g.add_card_to_battlefield(1, catalog::jace_vryns_prodigy());
    g.battlefield_find_mut(jace).unwrap().owner = 0;
    g.clear_sickness(jace);
    g.perform_action(GameAction::ActivateAbility {
        card_id: jace, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("{T}: loot");
    drain_stack(&mut g);
    let unbound = g
        .battlefield
        .iter()
        .find(|c| c.definition.name == "Jace, Telepath Unbound")
        .expect("flipped");
    assert_eq!(unbound.controller, 0, "back under its owner's control");
}

/// Esika gives other legendary creatures vigilance and a mana ability; her
/// back, The Prismatic Bridge, is cast for {W}{U}{B}{R}{G} (CR 712.9).
#[test]
fn esika_and_the_prismatic_bridge() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::esika_god_of_the_tree());
    let sisay = g.add_card_to_battlefield(0, catalog::sisay_weatherlight_captain());
    let c = g.computed_permanent(sisay).unwrap();
    assert!(c.keywords().contains(&Keyword::Vigilance));
    let bridge = g.add_card_to_hand(0, catalog::esika_god_of_the_tree());
    flood(&mut g);
    g.perform_action(GameAction::CastSpellBack { card_id: bridge, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("the MDFC back");
    drain_stack(&mut g);
    assert!(on_board(&g, 0, "The Prismatic Bridge").is_some());
}

/// Sisay grows by the colors among your other legendary permanents.
#[test]
fn sisay_counts_legendary_colors() {
    let mut g = main_phase();
    let sisay = g.add_card_to_battlefield(0, catalog::sisay_weatherlight_captain());
    assert_eq!(pt(&g, sisay), (2, 2));
    g.add_card_to_battlefield(0, catalog::kinnan_bonder_prodigy());
    assert_eq!(pt(&g, sisay), (4, 4), "green and blue");
}

/// Sisay fetches a legendary permanent card with mana value *less than* its
/// power: at 2 power a mana-value-2 legend stays in the library.
#[test]
fn sisay_fetches_below_its_power() {
    let mut g = main_phase();
    let sisay = g.add_card_to_battlefield(0, catalog::sisay_weatherlight_captain());
    let kinnan = g.add_card_to_library(0, catalog::kinnan_bonder_prodigy());
    activate(&mut g, sisay, 0, None).expect("Sisay at 2 power");
    assert!(g.players[0].library.iter().any(|c| c.id == kinnan), "mana value 2 is not less than 2");
    g.add_card_to_battlefield(0, catalog::the_tenth_doctor());
    activate(&mut g, sisay, 0, None).expect("Sisay at 4 power");
    assert!(g.battlefield_find(kinnan).is_some());
}

/// Hadana's Climb's third counter on one creature transforms it into the
/// Winged Temple of Orazca.
#[test]
fn hadanas_climb_reaches_the_temple() {
    let mut g = main_phase();
    let climb = g.add_card_to_battlefield(0, catalog::hadanas_climb());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
    assert_eq!(g.battlefield_find(climb).unwrap().definition.name, "Winged Temple of Orazca");
}

/// Kinnan: a nonland mana permanent makes one more mana.
#[test]
fn kinnan_doubles_up_mana_rocks() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::kinnan_bonder_prodigy());
    let ring = g.add_card_to_battlefield(0, catalog::sol_ring());
    g.players[0].mana_pool = Default::default();
    g.perform_action(GameAction::ActivateAbility {
        card_id: ring,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap Sol Ring");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 3, "two colorless and one more");
}

/// Kinnan adds a type the permanent produced: Llanowar Elves' {G} makes a
/// second {G}, not the {C} a printed-land-type read gave a creature.
#[test]
fn kinnan_mirrors_a_mana_creatures_color() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::kinnan_bonder_prodigy());
    let elves = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.battlefield_find_mut(elves).unwrap().summoning_sick = false;
    g.players[0].mana_pool = Default::default();
    g.perform_action(GameAction::ActivateAbility {
        card_id: elves,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap Llanowar Elves");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);
    assert_eq!(g.players[0].mana_pool.total(), 2);
}

/// Voldaren Pariah sacrifices three others to become the Abolisher, which
/// makes an opponent sacrifice three creatures.
#[test]
fn voldaren_pariah_abolishes() {
    let mut g = main_phase();
    let pariah = g.add_card_to_battlefield(0, catalog::voldaren_pariah());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    activate(&mut g, pariah, 0, None).expect("sacrifice three");
    assert_eq!(g.battlefield_find(pariah).unwrap().definition.name, "Abolisher of Bloodlines");
    assert_eq!(count(&g, 0, "Grizzly Bears"), 0);
    assert_eq!(count(&g, 1, "Grizzly Bears"), 0, "the opponent sacrifices three");
}

/// Liliana: another nontoken creature of yours dying flips her and makes a
/// 2/2 Zombie.
#[test]
fn liliana_becomes_the_defiant_necromancer() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::liliana_heretical_healer());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(bear))).expect("bolt the bear");
    assert!(on_board(&g, 0, "Liliana, Defiant Necromancer").is_some());
    assert_eq!(count(&g, 0, "Zombie"), 1);
}

/// Dowsing Dagger gives an opponent two 0/2 Plants; connecting may
/// transform it into Lost Vale.
#[test]
fn dowsing_dagger_finds_the_lost_vale() {
    let mut g = main_phase();
    let dagger = g.add_card_to_hand(0, catalog::dowsing_dagger());
    cast(&mut g, dagger, Some(Target::Player(1))).expect("cast");
    assert_eq!(count(&g, 1, "Plant"), 2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    flood(&mut g);
    g.perform_action(GameAction::Equip { equipment: dagger, target: bear }).expect("equip");
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (4, 3));
    g.clear_sickness(bear);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    while g.step != TurnStep::EndCombat {
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(g.battlefield_find(dagger).map(|c| c.definition.name), Some("Lost Vale"));
}

/// Nissa, Vastwood Seer fetches a Forest and flips on the seventh land.
#[test]
fn nissa_flips_on_the_seventh_land() {
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::forest());
    let nissa = g.add_card_to_hand(0, catalog::nissa_vastwood_seer());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    cast(&mut g, nissa, None).expect("cast");
    let forest = g.players[0].hand.iter().find(|c| c.definition.name == "Forest").map(|c| c.id).expect("fetched");
    for _ in 0..6 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    g.perform_action(GameAction::PlayLand(forest)).expect("the seventh land");
    drain_stack(&mut g);
    assert!(on_board(&g, 0, "Nissa, Sage Animist").is_some());
}

/// Kolvori gets +4/+2 and vigilance with three legendary creatures.
#[test]
fn kolvori_with_three_legends() {
    let mut g = main_phase();
    let kolvori = g.add_card_to_battlefield(0, catalog::kolvori_god_of_kinship());
    g.add_card_to_battlefield(0, catalog::kinnan_bonder_prodigy());
    assert_eq!(pt(&g, kolvori), (2, 4));
    g.add_card_to_battlefield(0, catalog::sisay_weatherlight_captain());
    assert_eq!(pt(&g, kolvori), (6, 6));
    assert!(g.computed_permanent(kolvori).unwrap().keywords().contains(&Keyword::Vigilance));
}

/// The Ringhart Crest's {G} casts only a creature spell of the chosen type
/// or a legendary creature spell (CR 106.6 — a spending restriction).
#[test]
fn ringhart_crest_mana_is_restricted() {
    use crabomination::card::CreatureType;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = main_phase();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::CreatureType(CreatureType::Elf)]));
    let crest = g.add_card_to_hand(0, catalog::kolvori_god_of_kinship());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellBack { card_id: crest, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast The Ringhart Crest");
    drain_stack(&mut g);
    g.players[0].mana_pool.empty();
    let try_cast = |g: &mut GameState, id: CardId| {
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
    };
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    assert!(try_cast(&mut g, bears).is_err(), "a Bear isn't an Elf or legendary");
    g.players[0].mana_pool.empty();
    let kinnan = g.add_card_to_hand(0, catalog::kinnan_bonder_prodigy());
    g.players[0].mana_pool.add(Color::Blue, 1);
    try_cast(&mut g, kinnan).expect("a legendary creature spell takes the Crest's {G}");
    drain_stack(&mut g);
    assert!(on_board(&g, 0, "Kinnan, Bonder Prodigy").is_some());
}

/// Journey to Eternity — the enchanted creature dying comes back, then the
/// Aura returns transformed as Atzal (CR 712.11a — it returns transformed).
#[test]
fn journey_to_eternity_returns_as_atzal() {
    let mut g = main_phase();
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let journey = g.add_card_to_hand(0, catalog::journey_to_eternity());
    cast(&mut g, journey, Some(Target::Permanent(bears))).expect("enchant the Bears");
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(bears))).expect("bolt the Bears");
    assert!(on_board(&g, 0, "Grizzly Bears").is_some(), "the Bears come back");
    assert!(on_board(&g, 0, "Atzal, Cave of Eternity").is_some(), "the Aura returns transformed");
    assert!(on_board(&g, 0, "Journey to Eternity").is_none());
}

/// CR 508.1d — Gideon, Battle-Forged's +2: the target creature attacks
/// Gideon during its controller's next turn if able; its other creatures
/// are free, and the lure ends with that turn.
#[test]
fn cr_508_1d_gideon_battle_forged_lures_one_creature() {
    let mut g = main_phase();
    let gideon = g.add_card_to_battlefield(0, *catalog::kytheon_hero_of_akros().back_face.unwrap());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let elves = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: gideon,
        ability_index: 0,
        target: Some(Target::Permanent(bear)),
        x_value: None,
    })
    .expect("+2");
    drain_stack(&mut g);
    for id in [bear, elves] {
        g.clear_sickness(id);
    }
    g.turn_number += 1;
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let pw = AttackTarget::Planeswalker(gideon);
    let at = |id, t| Attack { attacker: id, target: t };
    let ok = |g: &GameState, a: Vec<Attack>| g.would_accept(GameAction::DeclareAttackers(a));
    assert!(!ok(&g, vec![]), "the Bears stayed home");
    assert!(!ok(&g, vec![at(bear, AttackTarget::Player(0))]), "the Bears aimed elsewhere");
    assert!(ok(&g, vec![at(bear, pw)]), "the Elves are free");
    assert!(ok(&g, vec![at(bear, pw), at(elves, AttackTarget::Player(0))]));
    let picked = crabomination::server::bot::pick_attacks(&g, 1);
    assert!(picked.iter().any(|a| a.attacker == bear && a.target == pw), "{picked:?}");
    g.step = TurnStep::End;
    for _ in 0..6 {
        if g.active_player_idx != 1 {
            break;
        }
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert!(g.players[1].creature_attack_lures.is_empty(), "the lure lasts one turn");
}

/// Azor's Gateway transforms only once the cards it exiled span five
/// different mana values — two Bears count once — and its controller picks
/// each exiled card.
#[test]
fn azors_gateway_counts_different_mana_values() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = main_phase();
    let gate = g.add_card_to_battlefield(0, catalog::azors_gateway());
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
    }
    let order = [
        g.add_card_to_hand(0, catalog::grizzly_bears()),
        g.add_card_to_hand(0, catalog::grizzly_bears()),
        g.add_card_to_hand(0, catalog::llanowar_elves()),
        g.add_card_to_hand(0, catalog::forest()),
        g.add_card_to_hand(0, catalog::journey_to_eternity()),
        g.add_card_to_hand(0, catalog::serra_angel()),
    ];
    g.decider = Box::new(ScriptedDecider::new(order.iter().map(|&id| DecisionAnswer::Discard(vec![id]))));
    for (i, id) in order.into_iter().enumerate() {
        g.battlefield_find_mut(gate).unwrap().tapped = false;
        activate(&mut g, gate, 0, None).expect("{1}, {T}");
        assert!(g.exile.iter().any(|c| c.id == id), "the chosen card was exiled");
        let flipped = on_board(&g, 0, "Sanctum of the Sun").is_some();
        assert_eq!(flipped, i == 5, "after exile #{}", i + 1);
    }
}

/// Chandra, Fire of Kaladesh flips once *she* has dealt 3 damage this
/// turn — a Lightning Bolt to the same opponent doesn't count.
#[test]
fn chandra_flips_after_dealing_three_herself() {
    let mut g = main_phase();
    let chandra = g.add_card_to_battlefield(0, catalog::chandra_fire_of_kaladesh());
    g.clear_sickness(chandra);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Player(1))).expect("bolt the opponent");
    for i in 0..3 {
        let id = on_board(&g, 0, "Chandra, Fire of Kaladesh").expect("still unflipped");
        g.battlefield_find_mut(id).unwrap().tapped = false;
        activate(&mut g, id, 0, Some(Target::Player(1))).expect("ping");
        assert_eq!(on_board(&g, 0, "Chandra, Roaring Flame").is_some(), i == 2, "after ping #{}", i + 1);
    }
}

/// The snow duals enter tapped (table-driven).
#[test]
fn snow_duals_enter_tapped() {
    for def in [catalog::rimewood_falls(), catalog::woodland_chasm()] {
        let mut g = main_phase();
        let id = g.add_card_to_hand(0, def);
        g.perform_action(GameAction::PlayLand(id)).expect("play");
        assert!(g.battlefield_find(id).unwrap().tapped);
    }
}

/// Dennick, Pious Apprentice — cards in graveyards can't be targeted.
#[test]
fn dennick_locks_graveyards_out_of_targeting() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::dennick_pious_apprentice());
    let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let raise = g.add_card_to_hand(0, catalog::raise_dead());
    assert!(cast(&mut g, raise, Some(Target::Permanent(dead))).is_err());
}

/// Dennick, Pious Apparition investigates when creature *cards* reach a
/// graveyard from anywhere — a mill counts (the def heard only deaths) — once
/// a turn however many.
#[test]
fn dennick_apparition_investigates_on_milled_creature_cards() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = main_phase();
    let dennick = g.add_card_to_battlefield(0, catalog::dennick_pious_apprentice());
    g.transform_permanent(dennick, &mut vec![]);
    for _ in 0..2 {
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    let mut ctx = EffectContext::for_ability(dennick, 0, None);
    ctx.source = Some(dennick);
    let mill = Effect::Mill { who: Selector::Player(PlayerRef::Seat(1)), amount: Value::Const(2) };
    let ev = g.resolve_effect(&mill, &ctx).expect("mill");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    let clues = g.battlefield.iter().filter(|c| c.definition.name == "Clue").count();
    assert_eq!(clues, 1, "two creature cards milled: one Clue (once each turn)");
}

/// Archangel Avacyn transforms at the beginning of the *next* upkeep — the
/// opponent's, when her creature dies on your turn.
#[test]
fn archangel_avacyn_transforms_at_the_next_players_upkeep() {
    let mut g = main_phase();
    let avacyn = g.add_card_to_battlefield(0, catalog::archangel_avacyn());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(bear))).expect("Bolt the Bears");
    for _ in 0..40 {
        if g.active_player_idx == 1 && g.step == TurnStep::Draw {
            break;
        }
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(g.active_player_idx, 1);
    assert_eq!(g.battlefield_find(avacyn).map(|c| c.definition.name), Some("Avacyn, the Purifier"));
}

/// Gideon, Battle-Forged's 0: a 4/4 indestructible creature this turn, and
/// damage that would be dealt to him is prevented (it isn't loyalty loss).
#[test]
fn gideon_battle_forged_zero_prevents_damage_to_him() {
    let mut g = main_phase();
    let kytheon = g.add_card_to_battlefield(0, catalog::kytheon_hero_of_akros());
    let mut ctx = EffectContext::for_ability(kytheon, 0, None);
    ctx.source = Some(kytheon);
    let ev = g.resolve_effect(&crabomination::effect::Effect::ExileSelfReturnTransformed, &ctx).expect("flip");
    g.dispatch_triggers_for_events(&ev);
    let gideon = on_board(&g, 0, "Gideon, Battle-Forged").expect("the planeswalker side");
    loyalty(&mut g, gideon, 2, None);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(gideon))).expect("Bolt Gideon");
    let c = g.battlefield_find(gideon).expect("still here");
    assert_eq!(c.counter_count(CounterType::Loyalty), 3, "no damage got through");
}

/// Arlinn, the Pack's Hope's +1 lasts until your next turn: a creature cast
/// on the opponent's turn has flash and enters with the extra counter.
#[test]
fn arlinn_packs_hope_plus_one_lasts_until_your_next_turn() {
    let mut g = main_phase();
    library(&mut g, 0, 3);
    library(&mut g, 1, 3);
    let arlinn = g.add_card_to_battlefield(0, catalog::arlinn_the_packs_hope());
    loyalty(&mut g, arlinn, 0, None);
    for _ in 0..40 {
        if g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain {
            break;
        }
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(g.active_player_idx, 1);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    flood(&mut g);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("flash on the opponent's turn");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Withengar Unbound — a player losing the game puts thirteen +1/+1 counters
/// on it.
#[test]
fn withengar_grows_when_a_player_loses() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let elbrus = g.add_card_to_battlefield(0, catalog::elbrus_the_binding_blade());
    let mut ctx = EffectContext::for_ability(elbrus, 0, None);
    ctx.source = Some(elbrus);
    let ev = g.resolve_effect(&crabomination::effect::Effect::Transform { what: crabomination::effect::Selector::This }, &ctx);
    if let Ok(ev) = ev {
        g.dispatch_triggers_for_events(&ev);
    }
    assert_eq!(g.battlefield_find(elbrus).map(|c| c.definition.name), Some("Withengar Unbound"));
    g.players[2].life = 0;
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(elbrus).unwrap().counter_count(CounterType::PlusOnePlusOne), 13);
}

/// Liliana, Defiant Necromancer's −8 emblem: a creature that dies returns
/// under your control at the beginning of the next end step.
#[test]
fn liliana_emblem_returns_the_dead_at_the_end_step() {
    let mut g = main_phase();
    library(&mut g, 0, 3);
    let lili = g.add_card_to_battlefield(0, catalog::liliana_heretical_healer());
    let mut ctx = EffectContext::for_ability(lili, 0, None);
    ctx.source = Some(lili);
    let ev = g.resolve_effect(&crabomination::effect::Effect::ExileSelfReturnTransformed, &ctx).expect("flip");
    g.dispatch_triggers_for_events(&ev);
    let lili = on_board(&g, 0, "Liliana, Defiant Necromancer").expect("the planeswalker side");
    g.battlefield_find_mut(lili).unwrap().add_counters(CounterType::Loyalty, 10);
    loyalty(&mut g, lili, 2, None);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(bear))).expect("Bolt");
    assert!(g.battlefield_find(bear).is_none(), "it died");
    for _ in 0..20 {
        if g.battlefield_find(bear).is_some() || g.step == TurnStep::Cleanup {
            break;
        }
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0), "back under Liliana's controller");
}

/// Nicol Bolas, the Arisen's −12 exiles all but the last card of target
/// player's library.
#[test]
fn nicol_bolas_the_arisen_leaves_one_card() {
    let mut g = main_phase();
    library(&mut g, 1, 6);
    let bolas = g.add_card_to_battlefield(0, catalog::nicol_bolas_the_ravager());
    let mut ctx = EffectContext::for_ability(bolas, 0, None);
    ctx.source = Some(bolas);
    let ev = g.resolve_effect(&crabomination::effect::Effect::ExileSelfReturnTransformed, &ctx).expect("flip");
    g.dispatch_triggers_for_events(&ev);
    let arisen = on_board(&g, 0, "Nicol Bolas, the Arisen").expect("the planeswalker side");
    g.battlefield_find_mut(arisen).unwrap().add_counters(CounterType::Loyalty, 10);
    loyalty(&mut g, arisen, 3, Some(Target::Player(1)));
    assert_eq!(g.players[1].library.len(), 1);
}

/// Tibalt, Cosmic Impostor's +2 exiles the top card of each library, and
/// its controller may play those cards (his emblem).
#[test]
fn tibalt_cosmic_impostor_plays_what_he_exiles() {
    let mut g = main_phase();
    library(&mut g, 0, 3);
    let theirs = g.add_card_to_library(1, catalog::grizzly_bears());
    let valki = g.add_card_to_battlefield(0, catalog::valki_god_of_lies());
    let mut ctx = EffectContext::for_ability(valki, 0, None);
    ctx.source = Some(valki);
    let ev = g.resolve_effect(&crabomination::effect::Effect::ExileSelfReturnTransformed, &ctx);
    if let Ok(ev) = ev {
        g.dispatch_triggers_for_events(&ev);
    }
    let tibalt = on_board(&g, 0, "Tibalt, Cosmic Impostor").unwrap_or_else(|| {
        let id = valki;
        g.battlefield_find(id).map(|_| id).expect("Tibalt")
    });
    loyalty(&mut g, tibalt, 0, None);
    let c = g.exile.iter().find(|c| c.id == theirs).expect("exiled");
    assert!(c.may_play_until.is_some_and(|p| p.player == 0), "yours to play");
}

/// Cosima, God of the Voyage: it exiles itself at upkeep; while so exiled,
/// each land you play adds a voyage counter, and declining one brings it
/// home with that many +1/+1 counters and draws that many. Exiled by
/// anything else, a land does nothing for it.
#[test]
fn cosima_voyages_and_comes_home_with_its_counters() {
    let mut g = main_phase();
    let cosima = g.add_card_to_battlefield(0, catalog::cosima_god_of_the_voyage());
    library(&mut g, 0, 5);
    let play = |g: &mut GameState, answer: bool| {
        g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(answer)]));
        g.players[0].lands_played_this_turn = 0;
        let land = g.add_card_to_hand(0, catalog::island());
        g.perform_action(GameAction::PlayLand(land)).expect("land");
        drain_stack(g);
    };
    let exiled = |g: &GameState| g.exile.iter().find(|c| c.id == cosima).map(|c| c.counter_count(CounterType::Voyage));
    // Not on the voyage: a land does nothing for it.
    play(&mut g, true);
    assert!(g.battlefield_find(cosima).is_some());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    g.step = TurnStep::PreCombatMain;
    assert_eq!(exiled(&g), Some(0), "set sail");
    play(&mut g, true);
    play(&mut g, true);
    assert_eq!(exiled(&g), Some(2));
    let hand = g.players[0].hand.len();
    play(&mut g, false);
    assert!(g.battlefield_find(cosima).is_some(), "home");
    assert_eq!(pt(&g, cosima), (4, 6), "two +1/+1 counters");
    assert_eq!(g.players[0].hand.len(), hand + 2, "drew two");
    // Exiled by something else, it doesn't voyage.
    g.remove_from_battlefield_to_exile(cosima);
    play(&mut g, false);
    assert!(g.battlefield_find(cosima).is_none(), "a plain exile stays exiled");
}

/// Valki's entry exiles "a creature card they revealed" from each opponent's
/// hand — its controller's pick (CR 608.2d), here the Bears over the Angel.
#[test]
fn valki_exiles_the_chosen_creature_card() {
    let mut g = main_phase();
    let angel = g.add_card_to_hand(1, catalog::serra_angel());
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![bear])]));
    let valki = g.add_card_to_hand(0, catalog::valki_god_of_lies());
    flood(&mut g);
    cast(&mut g, valki, None).expect("Valki");
    assert!(g.exile.iter().any(|c| c.id == bear));
    assert!(g.players[1].hand.iter().any(|c| c.id == angel));
}

/// Ludevic exiles X creature cards (X can't be 0) and, as it transforms
/// (CR 712.11), Olag becomes a copy of one of them except it's named Olag,
/// 4/4, a legendary blue and black Zombie (CR 707.9b), with X +1/+1 counters.
/// The exiled cards are "exiled with" Ludevic (CR 607.2a); an Island stays.
#[test]
fn ludevic_becomes_olag_as_a_copy() {
    use crabomination::card::{CreatureType, Supertype};
    let mut g = main_phase();
    let ludevic = g.add_card_to_battlefield(0, catalog::ludevic_necrogenius());
    for def in [catalog::serra_angel(), catalog::grizzly_bears(), catalog::llanowar_elves(), catalog::island()] {
        g.add_card_to_graveyard(0, def);
    }
    let x = |g: &mut GameState, x: u32| {
        flood(g);
        g.perform_action(GameAction::ActivateAbility {
            card_id: ludevic,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: Some(x),
            mode: None,
        })
    };
    assert!(x(&mut g, 0).is_err(), "X can't be 0");
    assert!(x(&mut g, 4).is_err(), "only three creature cards to exile");
    x(&mut g, 3).expect("exile all three");
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), 1, "the Island stays");
    assert_eq!(g.exile.iter().filter(|c| c.exiled_with == Some(ludevic)).count(), 3);
    let olag = g.computed_permanent(ludevic).expect("still on the battlefield");
    assert_eq!(olag.def.name, "Olag, Ludevic's Hubris");
    assert_eq!((olag.power, olag.toughness), (7, 7), "4/4 plus three counters");
    assert!(olag.keywords().contains(&Keyword::Flying), "a copy of Serra Angel");
    assert!(olag.subtypes().creature_types.contains(&CreatureType::Angel));
    assert!(olag.subtypes().creature_types.contains(&CreatureType::Zombie));
    assert!(olag.supertypes().contains(&Supertype::Legendary));
    for c in [Color::White, Color::Blue, Color::Black] {
        assert!(olag.colors.contains(c), "{c:?}");
    }
}

/// Pod find (seed 98876, game 50: an `unwrap` on a missing back face). Olag
/// as a copy of Chandra, Fire of Kaladesh pings a third time: "exile her,
/// then return her transformed". In exile the card is Ludevic again (CR
/// 712.4), so it comes back transformed — as Olag — instead of panicking.
#[test]
fn cr_712_11a_olag_copying_chandra_returns_transformed_without_panicking() {
    let mut g = main_phase();
    let ludevic = g.add_card_to_battlefield(0, catalog::ludevic_necrogenius());
    g.add_card_to_graveyard(0, catalog::chandra_fire_of_kaladesh());
    flood(&mut g);
    g.perform_action(GameAction::ActivateAbility {
        card_id: ludevic,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: Some(1),
        mode: None,
    })
    .expect("transform");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(ludevic).unwrap().def.name, "Olag, Ludevic's Hubris");
    for _ in 0..3 {
        g.clear_sickness(ludevic);
        g.battlefield_find_mut(ludevic).unwrap().tapped = false;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: ludevic,
            ability_index: 0,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("ping");
        drain_stack(&mut g);
        if g.battlefield_find(ludevic).is_none() {
            break;
        }
    }
    let back = g.battlefield.iter().find(|c| c.definition.name == "Olag, Ludevic's Hubris");
    assert!(back.is_some_and(|c| c.transformed), "returned with its back face up");
}
