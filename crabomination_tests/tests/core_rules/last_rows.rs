//! The two-hundred-thirty-third run: what was left of INCOMPLETE_CARDS' last
//! lists, one test a rule.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CounterType, CreatureType, Keyword, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::AttackTarget;
use crabomination::game::*;

fn creature_of(kind: CreatureType, mut def: CardDefinition) -> CardDefinition {
    def.subtypes.creature_types.push(kind);
    def
}

/// CR 509.1c — Blaze of Glory: it blocks each attacking creature, not just one,
/// and no declaration that leaves an attacker out is legal.
#[test]
fn blaze_of_glory_blocks_each_attacker() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("First", 1, 1, vec![]));
    let b = g.add_card_to_battlefield(0, body("Second", 1, 1, vec![]));
    let flyer = g.add_card_to_battlefield(0, body("Above", 1, 1, vec![Keyword::Flying]));
    let wall = g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![]));
    attack(&mut g, &[a, b, flyer], 1);
    put_on_stack(&mut g, 0, catalog::blaze_of_glory(), perm(wall));
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::DeclareBlockers);
    for short in [vec![], vec![(wall, a)], vec![(wall, b)]] {
        assert!(g.perform_action(GameAction::DeclareBlockers(short)).is_err());
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(wall, a), (wall, b)])).expect("both it can reach");
}

/// "This combat" and "this turn" part ways in an additional combat: Cathedral
/// Membrane hits what it blocked in the combat it died in, Venomous Breath
/// everything that fought its creature this turn.
#[test]
fn the_combats_blocks_are_not_the_turns() {
    for by_turn in [false, true] {
        let mut g = game(2);
        let first = g.add_card_to_battlefield(0, body("First", 0, 5, vec![]));
        let second = g.add_card_to_battlefield(0, body("Second", 4, 5, vec![]));
        let wall = g.add_card_to_battlefield(1, catalog::cathedral_membrane());
        g.additional_combat_phases = 1;
        attack(&mut g, &[first], 1);
        block(&mut g, &[(wall, first)]);
        step_to(&mut g, TurnStep::EndCombat);
        g.perform_action(GameAction::PassPriority).unwrap();
        attack(&mut g, &[second], 1);
        if by_turn {
            put_on_stack(&mut g, 0, catalog::venomous_breath(), perm(wall));
        }
        block(&mut g, &[(wall, second)]);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert!(!on_board(&g, wall) && !on_board(&g, second));
        assert_eq!(on_board(&g, first), !by_turn);
    }
}

/// Kodama of the Center Tree — X is the number of Spirits, not a pumped power.
#[test]
fn kodamas_soulshift_ignores_a_pump() {
    let mut g = game(2);
    let kodama = g.add_card_to_battlefield(0, catalog::kodama_of_the_center_tree());
    let dear = g.add_card_to_graveyard(0, creature_of(CreatureType::Spirit, CardDefinition { cost: crabomination::mana::cost(&[crabomination::mana::generic(3)]), ..body("Dear", 2, 2, vec![]) }));
    play(&mut g, 0, catalog::giant_growth(), perm(kodama));
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    play(&mut g, 0, catalog::murder(), perm(kodama));
    assert!(!on_board(&g, kodama));
    assert!(buried(&g, 0, dear), "one Spirit: nothing of mana value 3 comes back");
}

/// Vaevictis Asmadi, the Dire — every sacrifice comes before any card is
/// revealed, so a permanent one player reveals isn't there to be counted.
#[test]
fn vaevictis_sacrifices_come_first() {
    let mut g = game(2);
    let dragon = g.add_card_to_battlefield(0, catalog::vaevictis_asmadi_the_dire());
    let mine = g.add_card_to_battlefield(0, body("Mine", 1, 1, vec![]));
    let foe = g.add_card_to_battlefield(1, body("Foe", 1, 1, vec![]));
    for p in 0..2 {
        g.players[p].library.clear();
        g.add_card_to_library(p, body("Next", 3, 3, vec![]));
    }
    attack(&mut g, &[dragon], 1);
    drain_stack(&mut g);
    assert!(!on_board(&g, foe));
    let next = |p| g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == "Next").count();
    assert_eq!((next(0), next(1)), (1, 1));
    assert!(on_board(&g, dragon) != on_board(&g, mine) || !on_board(&g, mine));
}

/// CR 302.6-like — Johan's combat: attacking doesn't tap your creatures while he is
/// untapped, and nothing gains vigilance.
#[test]
fn johan_must_be_untapped_as_they_attack() {
    for tapped in [false, true] {
        let mut g = game(2);
        let johan = g.add_card_to_battlefield(0, catalog::johan());
        let a = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
        g.clear_sickness(a);
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        step_to(&mut g, TurnStep::BeginCombat);
        drain_stack(&mut g);
        assert!(!has(&g, a, &Keyword::Vigilance));
        g.battlefield_find_mut(johan).unwrap().tapped = tapped;
        attack(&mut g, &[a], 1);
        assert_eq!(g.battlefield_find(a).unwrap().tapped, tapped);
    }
}

/// Pyramids — the land isn't tapped, and "can't be regenerated" doesn't matter.
#[test]
fn pyramids_isnt_a_regeneration() {
    let mut g = game(2);
    let stone = g.add_card_to_battlefield(0, catalog::pyramids());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let guard = GameAction::ActivateAbility {
        card_id: stone,
        ability_index: 0,
        target: perm(land),
        additional_targets: vec![],
        x_value: None,
        mode: Some(1),
    };
    assert!(go(&mut g, 0, guard));
    let doom = Effect::DestroyNoRegen { what: Selector::Target(0) };
    for left in [true, false] {
        let mut ctx = crabomination::game::effects::EffectContext::for_ability(CardId(0), 1, perm(land));
        ctx.targets = vec![Target::Permanent(land)].into();
        g.resolve_effect(&doom, &ctx).unwrap();
        assert_eq!(on_board(&g, land), left);
        if left {
            assert!(!g.battlefield_find(land).unwrap().tapped);
        }
    }
}

/// Skeletonize — "a creature dealt damage this way": prevented damage doesn't count.
#[test]
fn skeletonize_wants_its_damage_dealt() {
    for prevented in [false, true] {
        let mut g = game(2);
        let foe = g.add_card_to_battlefield(1, body("Foe", 2, 4, if prevented { vec![Keyword::Protection(crabomination::mana::Color::Green)] } else { vec![] }));
        if prevented {
            let fog = Effect::PreventNextDamage { target: Selector::Target(0), amount: Value::Const(3) };
            let mut ctx = crabomination::game::effects::EffectContext::for_ability(CardId(0), 1, perm(foe));
            ctx.targets = vec![Target::Permanent(foe)].into();
            g.resolve_effect(&fog, &ctx).unwrap();
        }
        play(&mut g, 0, catalog::skeletonize(), perm(foe));
        assert!(on_board(&g, foe));
        play(&mut g, 0, catalog::murder(), perm(foe));
        let bones = g.battlefield.iter().filter(|c| c.controller == 0 && c.is_token).count();
        assert_eq!(bones, usize::from(!prevented));
    }
}

/// Heliod's Punishment twice on one creature: an activation is one Aura's.
#[test]
fn two_punishments_keep_their_own_counters() {
    let mut g = game(2);
    let foe = g.add_card_to_battlefield(1, body("Foe", 2, 2, vec![]));
    g.clear_sickness(foe);
    let auras = [0, 0].map(|p| play(&mut g, p, catalog::heliods_punishment(), perm(foe)));
    assert!(go(&mut g, 1, ability(foe, 0, None)));
    let left: u32 = auras.iter().map(|a| g.battlefield_find(*a).unwrap().counter_count(CounterType::Task)).sum();
    assert_eq!(left, 7);
}

/// Decaying Soil — the seventh card can't use the ability its own arrival grants
/// (CR 603.10a: a leaves-the-battlefield trigger looks back).
#[test]
fn decaying_soil_needs_seven_before() {
    for (before, back) in [(6, false), (7, true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::decaying_soil());
        let mine = g.add_card_to_battlefield(0, body("Mine", 2, 2, vec![]));
        for _ in 0..before {
            g.add_card_to_graveyard(0, catalog::forest());
        }
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        fund(&mut g, 0);
        play(&mut g, 1, catalog::murder(), perm(mine));
        assert_eq!(held(&g, 0, mine), back, "{before} cards before");
    }
}

/// Shuriken deals the damage: a creature with protection from artifacts takes none.
#[test]
fn shuriken_is_the_source() {
    let mut g = game(2);
    let thrower = g.add_card_to_battlefield(0, body("Thrower", 1, 1, vec![]));
    let star = g.add_card_to_battlefield(0, catalog::shuriken());
    g.battlefield_find_mut(star).unwrap().attached_to = Some(thrower);
    g.clear_sickness(thrower);
    let foe = g.add_card_to_battlefield(1, body("Foe", 1, 5, vec![Keyword::PreventDamageFromMatching(std::sync::Arc::new(R::Artifact))]));
    assert!(go(&mut g, 0, ability(thrower, 0, perm(foe))));
    assert_eq!(g.battlefield_find(foe).unwrap().damage, 0);
    assert_eq!(g.battlefield_find(star).unwrap().controller, 1);
}

/// Whiskervale Forerunner — on your turn the creature may still go to hand.
#[test]
fn whiskervale_forerunner_may_keep_the_card() {
    for deploy in [true, false] {
        let mut g = game(2);
        let mouse = g.add_card_to_battlefield(0, catalog::whiskervale_forerunner());
        g.players[0].library.clear();
        let find = g.add_card_to_library(0, body("Find", 1, 1, vec![]));
        g.players[0].wants_ui = true;
        put_on_stack(&mut g, 0, catalog::giant_growth(), perm(mouse));
        for _ in 0..12 {
            match g.pending_decision.as_ref().map(|d| d.decision.clone()) {
                Some(crabomination::decision::Decision::SearchLibrary { .. }) => {
                    g.submit_decision(DecisionAnswer::Search(Some(find))).unwrap();
                }
                Some(_) => {
                    g.submit_decision(DecisionAnswer::Bool(deploy)).unwrap();
                }
                None if g.stack.is_empty() => break,
                None => {
                    g.perform_action(GameAction::PassPriority).unwrap();
                }
            }
        }
        assert_eq!((on_board(&g, find), held(&g, 0, find)), (deploy, !deploy));
    }
}

/// CR 508.4 — Jet, Rebel Leader's creature attacks whom its controller picks.
#[test]
fn jets_recruit_picks_its_own_defender() {
    let mut g = game(3);
    let jet = g.add_card_to_battlefield(0, catalog::jet_rebel_leader());
    g.players[0].library.clear();
    let find = g.add_card_to_library(0, body("Find", 1, 1, vec![]));
    g.players[0].wants_ui = true;
    attack(&mut g, &[jet], 1);
    for _ in 0..12 {
        let Some(d) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else {
            if g.stack.is_empty() { break }
            g.perform_action(GameAction::PassPriority).unwrap();
            continue;
        };
        let answer = match &d {
            crabomination::decision::Decision::ChooseTarget { .. } => DecisionAnswer::Target(Target::Player(2)),
            crabomination::decision::Decision::ChooseCards { .. } => DecisionAnswer::Cards(vec![find]),
            crabomination::decision::Decision::SearchLibrary { .. } => DecisionAnswer::Search(Some(find)),
            other => panic!("{other:?}"),
        };
        g.submit_decision(answer).unwrap();
    }
    assert!(g.attacking().iter().any(|a| a.attacker == find && a.target == AttackTarget::Player(2)));
}

/// Riveteers Provocateur — "without blitz": a card that has it already isn't chosen.
#[test]
fn riveteers_provocateur_skips_a_card_with_blitz() {
    let mut g = game(2);
    let own = g.add_card_to_hand(0, catalog::riveteers_provocateur());
    let bear = g.add_card_to_hand(0, body("Bear", 2, 2, vec![]));
    for (id, ok) in [(own, false), (bear, true)] {
        assert_eq!(g.evaluate_requirement_static(&R::HasBlitz.negate(), &Target::Permanent(id), 0, None), ok);
    }
}

/// "Until the next end step" — Niko's Shards are Shards again as it comes, before anything else there.
#[test]
fn nikos_shards_revert_at_the_end_step() {
    let mut g = game(2);
    let niko = g.add_card_to_battlefield(0, catalog::niko_light_of_hope());
    g.clear_sickness(niko);
    let shard = |g: &GameState, name: &str| g.battlefield.iter().filter(|c| c.is_token && c.definition.name == name).count();
    let etb = catalog::niko_light_of_hope().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_ability(niko, 0, None);
    g.resolve_effect(&etb, &ctx).unwrap();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(go(&mut g, 0, ability(niko, 0, perm(bear))));
    assert_eq!(shard(&g, "Grizzly Bears"), 2);
    step_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!((shard(&g, "Grizzly Bears"), shard(&g, "Shard")), (0, 2));
    assert!(on_board(&g, bear));
}

/// A seat nobody answers for keeps the life "target player gains", and never burns its own face:
/// a "for each" or a pinned X around the damage doesn't hide it.
#[test]
fn a_headless_seat_aims_both_ways_right() {
    use crabomination::effect::{PlayerRef, shortcut::target_filtered};
    let mut g = game(3);
    let gain = Effect::GainLife { who: target_filtered(R::Player), amount: Value::Const(3) };
    assert_eq!(g.auto_target_for_effect(&gain, 1), Some(Target::Player(1)));
    let any = || Selector::TargetFiltered { slot: 0, filter: R::any_target() };
    let hit = Effect::DealDamage { to: any(), amount: Value::Const(1) };
    let each = Effect::ForEach { selector: Selector::Player(PlayerRef::EachPlayer), body: Box::new(hit.clone()) };
    let pinned = Effect::WithX { x: Value::Const(2), body: Box::new(hit) };
    for e in [each, pinned] {
        assert!(e.player_slot_is_hostile(0, None));
        assert_ne!(g.auto_target_for_effect(&e, 1), Some(Target::Player(1)));
    }
    let _ = &mut g;
}

/// Whose side a headless seat aims a spell at, class by class (`meta_sweep aimed` finds the rest):
/// a pump written "0 - X" is a shrink, "untap it and gain control of it" is a theft, what strips a
/// hand or a board isn't for its caster, and a card goes back to your own hand first.
#[test]
fn a_headless_seat_aims_each_class_at_the_right_side() {
    use crabomination::card::CardDefinition;
    let theirs: [fn() -> CardDefinition; 20] = [
        catalog::death_wind, catalog::drown_in_filth, catalog::faerie_fencing, catalog::deserts_due,
        catalog::flash_conscription,
        catalog::identity_crisis, catalog::suppress, catalog::memoricide, catalog::slaughter_games, catalog::blackmail,
        catalog::stunted_growth, catalog::rivers_rebuke, catalog::arms_of_hadar, catalog::polymorphists_jest, catalog::mass_diminish,
        catalog::primeval_light, catalog::hint_of_insanity, catalog::lobotomy, catalog::ego_erasure, catalog::vensers_diffusion,
    ];
    let mine: [fn() -> CardDefinition; 7] =
        [|| CardDefinition { effect: catalog::vault_plunderer().triggered_abilities[0].effect.clone(), ..catalog::vault_plunderer() }, catalog::atrocious_experiment, catalog::revive_the_fallen, catalog::pulse_of_murasa, catalog::disturbing_plot, catalog::exponential_growth, catalog::mine_excavation];
    let mut g = game(2);
    for p in 0..2 {
        g.players[p].hostile_player_targets = true;
        for d in [catalog::grizzly_bears(), catalog::serra_angel(), catalog::sol_ring(), catalog::glorious_anthem()] {
            g.add_card_to_battlefield(p, d);
        }
        for d in [catalog::llanowar_elves(), catalog::mind_stone()] {
            g.add_card_to_graveyard(p, d);
        }
        g.add_card_to_hand(p, catalog::forest());
    }
    let side = |g: &GameState, t: &Target| match t {
        Target::Player(p) => *p,
        Target::Permanent(id) => g
            .battlefield_find(*id)
            .map(|c| c.controller)
            .unwrap_or_else(|| (0..2).find(|&p| g.players[p].graveyard.iter().any(|c| c.id == *id)).expect("somewhere")),
    };
    for (cards, want) in [(&theirs[..], 1usize), (&mine[..], 0)] {
        for card in cards {
            let def = card();
            let t = g.auto_targets_for_effect_all_slots(&def.effect, 0, None).0.unwrap_or_else(|| panic!("{} aims at nothing", def.name));
            assert_eq!(side(&g, &t), want, "{} at {t:?}", def.name);
        }
    }
}

/// An Aura cast for free goes where its bonus is wanted.
#[test]
fn a_free_aura_finds_its_side() {
    let table = [(catalog::eldrazi_conscription(), 0usize), (catalog::splinter_twin(), 0), (catalog::pacifism(), 1), (catalog::capture_sphere(), 1), (catalog::parasitic_impetus(), 1)];
    for (aura, want) in table {
        let mut g = game(2);
        let hosts = [0, 1].map(|p| g.add_card_to_battlefield(p, catalog::serra_angel()));
        let effect = aura.effect.clone();
        let id = g.add_card_to_exile(0, aura);
        assert_eq!(g.auto_target_for_effect_avoiding(&effect, 0, Some(id)), Some(Target::Permanent(hosts[want])));
    }
}

/// CR 613.1d / 613.8 — "legendary creatures you control" is asked of the creature as it is now: what
/// a static made legendary (layer 4) gets the pump and the keyword that ask about it.
#[test]
fn a_creature_made_legendary_is_legendary_to_the_lords() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::hill_giant());
    let kolvori = g.add_card_to_battlefield(0, catalog::kolvori_god_of_kinship());
    let research = g.add_card_to_battlefield(0, catalog::combat_research());
    g.battlefield_find_mut(research).unwrap().attached_to = Some(other);
    g.add_card_to_battlefield(0, catalog::day_of_destiny());
    let pt = |g: &GameState, id| g.computed_permanent(id).map(|c| (c.power, c.toughness)).unwrap();
    assert_eq!((pt(&g, bear), pt(&g, other), pt(&g, kolvori)), ((2, 2), (3, 3), (4, 6)));
    g.add_card_to_battlefield(1, catalog::leyline_of_singularity());
    assert_eq!((pt(&g, bear), pt(&g, other), pt(&g, kolvori)), ((4, 4), (6, 6), (8, 8)));
    assert!(g.computed_permanent(kolvori).unwrap().keywords().contains(&Keyword::Vigilance));
}

/// CR 613.1d — a filter that names a card type reads the type the permanent has, on the battlefield
/// and off it: under Encroaching Mycosynth nothing of yours is a nonartifact creature.
#[test]
fn a_named_card_type_is_the_current_one() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::encroaching_mycosynth());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let deck = g.add_card_to_library(0, catalog::hill_giant());
    let kind = R::HasCardType(CardType::Artifact);
    let deck_card = g.players[0].library.iter().find(|c| c.id == deck).unwrap();
    assert!(g.evaluate_requirement_on_card(&kind, deck_card, 0), "a card you own");
    put_on_stack(&mut g, 0, catalog::organic_extinction(), None);
    drain_stack(&mut g);
    assert!(g.battlefield_find(mine).is_some() && g.battlefield_find(theirs).is_none());
}

/// Radiance reaches "each other creature that shares a color": an artifact creature brings no
/// noncreature artifact along.
#[test]
fn radiance_keeps_to_creatures() {
    let mut g = game(2);
    let construct = || CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], ..catalog::savannah_lions() };
    let [a, b] = [0, 1].map(|p| g.add_card_to_battlefield(p, construct()));
    let relic = g.add_card_to_battlefield(0, CardDefinition { card_types: vec![CardType::Artifact], ..catalog::savannah_lions() });
    let power = |g: &GameState, id| g.computed_permanent(id).unwrap().power;
    let before = [a, b, relic].map(|id| power(&g, id));
    put_on_stack(&mut g, 0, catalog::wojek_siren(), perm(a));
    drain_stack(&mut g);
    assert_eq!([a, b, relic].map(|id| power(&g, id)), [before[0] + 1, before[1] + 1, before[2]]);
}

/// Underhanded Designs at a table: the {1} drains every opponent, whoever answers.
#[test]
fn underhanded_designs_drains_the_table() {
    let mut g = game(4);
    g.add_card_to_battlefield(0, catalog::underhanded_designs());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    put_on_stack(&mut g, 0, catalog::sol_ring(), None);
    drain_stack(&mut g);
    assert_eq!([1, 2, 3].map(|p| g.players[p].life), [19; 3]);
}

/// CR 613.8 — a chain of layer-4 effects: an enchantment is an artifact, so a creature, so pumped.
#[test]
fn a_chain_of_type_changes_reaches_the_anthem() {
    let mut g = game(2);
    let anthem = g.add_card_to_battlefield(0, catalog::glorious_anthem());
    g.add_card_to_battlefield(0, catalog::march_of_the_machines());
    g.add_card_to_battlefield(0, catalog::encroaching_mycosynth());
    let cp = g.computed_permanent(anthem).unwrap();
    assert!(cp.card_types().contains(&CardType::Creature));
    assert_eq!((cp.power, cp.toughness), (4, 4));
}

/// CR 608.2h — Nasty End: the sacrificed creature is looked back on as the legendary it was.
#[test]
fn a_sacrificed_creature_was_legendary() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::leyline_of_singularity());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hand = g.players[0].hand.len();
    put_on_stack(&mut g, 0, catalog::nasty_end(), None);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 3);
}

/// Saltwater Stalwart — "target player draws a card" is a choice: its controller's, not whom it hit.
#[test]
fn saltwater_stalwart_draws_for_its_own_side() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::saltwater_stalwart());
    let hands = [0, 1].map(|p| g.players[p].hand.len());
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    assert_eq!([0, 1].map(|p| g.players[p].hand.len()), [hands[0] + 1, hands[1]]);
}

/// A body behind "you may pay", "reveal any number", "exile from your graveyard" or a die is aimed as the body is,
/// and "untap target creature and gain control of it" is a theft however the theft is written.
#[test]
fn a_headless_seat_aims_a_paid_body_as_its_body() {
    let trigger = |d: crabomination::card::CardDefinition, i: usize| d.triggered_abilities[i].effect.clone();
    let table = [
        (trigger(catalog::jubilant_mascot(), 0), 0),
        (trigger(catalog::neyith_of_the_dire_hunt(), 2), 0),
        (trigger(catalog::forgotten_harvest(), 0), 0),
        (catalog::growth_spurt().effect.clone(), 0),
        (catalog::scent_of_ivy().effect.clone(), 0),
        (catalog::ivy_seer().activated_abilities[0].effect.clone(), 0),
        (catalog::overtaker().activated_abilities[0].effect.clone(), 1),
    ];
    let mut g = game(2);
    let hosts = [0, 1].map(|p| {
        g.players[p].hostile_player_targets = true;
        [0; 2].map(|_| g.add_card_to_battlefield(p, catalog::serra_angel()))
    });
    let wrong: Vec<usize> = table
        .iter()
        .enumerate()
        .filter(|(_, (effect, want))| {
            !matches!(g.auto_targets_for_effect_all_slots(effect, 0, None).0, Some(Target::Permanent(t)) if hosts[*want].contains(&t))
        })
        .map(|(i, _)| i)
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    let inkling = trigger(catalog::emeritus_of_truce(), 0);
    assert_eq!(g.auto_target_for_effect(&inkling, 0), Some(Target::Player(0)));
}

/// Xyris — "you and that player each draw that many cards": that player is whom it hit.
#[test]
fn xyris_deals_cards_to_both_sides() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::xyris_the_writhing_storm());
    let hands = [0, 1].map(|p| g.players[p].hand.len());
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    assert_eq!([0, 1].map(|p| g.players[p].hand.len()), [hands[0] + 3, hands[1] + 3]);
}

/// A size that counts artifacts counts what a static makes one, in play and in a graveyard; a base
/// size for "nonlegendary creatures" skips the creature made legendary (CR 613.8).
#[test]
fn counted_sizes_see_the_current_types() {
    let mut g = game(2);
    let armor = g.add_card_to_battlefield(0, catalog::iron_man_armor());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let fiend = g.add_card_to_battlefield(0, catalog::slag_fiend());
    g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let my_curse = g.add_card_to_battlefield(1, catalog::curse_of_conformity());
    g.battlefield_find_mut(my_curse).unwrap().attached_to_player = Some(0);
    g.add_card_to_battlefield(0, catalog::encroaching_mycosynth());
    g.add_card_to_battlefield(0, catalog::leyline_of_singularity());
    fund(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility { card_id: armor, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).expect("animate");
    drain_stack(&mut g);
    let pt = |id| g.computed_permanent(id).map(|c| (c.power, c.toughness)).unwrap();
    assert_eq!(pt(fiend), (1, 1), "the Elves, and no curse on a legendary creature");
    assert_eq!(pt(armor), (5, 5), "all five nonland permanents");
}
