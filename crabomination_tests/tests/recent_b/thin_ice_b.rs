//! Every way a spell is copied, asked the same two questions; and the seams between one entry path and another.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

const FACE: Target = Target::Player(1);

fn act(g: &mut GameState, action: GameAction) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(action).unwrap();
    drain_stack(g);
}

/// The ways: what is in play beforehand, and the play itself. Without help each makes one copy, 1, 2 or 3 damage apiece.
type Way = (&'static str, i32, Option<CardDefinition>, fn(&mut GameState));

fn ways() -> Vec<Way> {
    let bolt = |g: &mut GameState| {
        cast(g, catalog::lightning_bolt(), &[FACE]);
    };
    let bolt_copied = |g: &mut GameState| {
        script(g, [yes()]);
        cast(g, catalog::lightning_bolt(), &[FACE]);
    };
    vec![
        ("storm", 1, None, |g| {
            cast(g, catalog::grapeshot(), &[FACE]);
        }),
        ("replicate", 1, None, |g| {
            let card_id = hand(g, 0, catalog::pyromatics());
            act(g, GameAction::CastSpellReplicate { card_id, times: 1, target: Some(FACE), additional_targets: vec![], mode: None, x_value: None });
        }),
        ("conspire", 3, None, |g| {
            let conspire_creatures = [ready(g, 0, catalog::raging_goblin()), ready(g, 0, catalog::raging_goblin())];
            let card_id = hand(g, 0, catalog::burn_trail());
            act(g, GameAction::CastSpellConspire { card_id, conspire_creatures, target: Some(FACE), additional_targets: vec![], mode: None, x_value: None });
        }),
        ("twincast", 3, None, |g| {
            let it = announce(g, 0, catalog::lightning_bolt(), &[FACE]);
            announce(g, 0, catalog::reverberate(), &[perm(it)]);
            drain_stack(g);
        }),
        ("dualcaster", 3, None, |g| {
            let it = announce(g, 0, catalog::lightning_bolt(), &[FACE]);
            script(g, [DecisionAnswer::Target(perm(it))]);
            announce(g, 0, catalog::dualcaster_mage(), &[]);
            drain_stack(g);
        }),
        ("swarm intelligence", 3, Some(catalog::swarm_intelligence()), bolt_copied),
        ("double vision", 3, Some(catalog::double_vision()), bolt),
        ("bonus round", 3, None, |g| {
            cast(g, catalog::bonus_round(), &[]);
            cast(g, catalog::lightning_bolt(), &[FACE]);
        }),
        ("increasing vengeance", 3, None, |g| {
            let it = announce(g, 0, catalog::lightning_bolt(), &[FACE]);
            announce(g, 0, catalog::increasing_vengeance(), &[perm(it)]);
            drain_stack(g);
        }),
        ("galvanic iteration", 3, None, |g| {
            cast(g, catalog::galvanic_iteration(), &[]);
            cast(g, catalog::lightning_bolt(), &[FACE]);
        }),
    ]
}

/// CR 614.1a: "if you would copy a spell one or more times, instead copy it that many times plus an additional time", however it is copied.
#[test]
fn cr_614_1a_a_twinning_staff_beside_every_copier() {
    for staffs in 0..3 {
        for (how, each, beside, play) in ways() {
            let mut g = pod(2);
            if let Some(d) = beside {
                ready(&mut g, 0, d);
            }
            for _ in 0..staffs {
                ready(&mut g, 0, catalog::twinning_staff());
            }
            // One spell before it, for storm.
            cast(&mut g, catalog::ornithopter(), &[]);
            let was = life(&g, 1);
            play(&mut g);
            assert_eq!(was - life(&g, 1), each * (2 + staffs), "{how}, {staffs} staffs: {}", asked(&g));
        }
    }
}

/// Magecraft: "whenever you cast or copy an instant or sorcery spell" (CR 707.10: a copy isn't cast), once a copy.
#[test]
fn cr_707_10_magecraft_beside_every_copier() {
    for (how, _, beside, play) in ways() {
        let mut g = pod(2);
        if let Some(d) = beside {
            ready(&mut g, 0, d);
        }
        cast(&mut g, catalog::ornithopter(), &[]);
        ready(&mut g, 0, catalog::storm_kiln_artist());
        ready(&mut g, 0, catalog::young_pyromancer());
        play(&mut g);
        // A second spell did the copying in some.
        let casts = match how {
            "twincast" | "bonus round" | "increasing vengeance" | "galvanic iteration" => 2,
            _ => 1,
        };
        assert_eq!((named(&g, "Elemental"), named(&g, "Treasure")), (casts, casts + 1), "{how}");
    }
}

/// CR 122.6: a permanent that enters with counters had them put on it, by every path; a doubler doubles each.
#[test]
fn cr_122_6_counters_it_enters_with_are_put_on_it() {
    type Path = fn(&mut GameState) -> CardId;
    let paths: [(&str, Path); 4] = [
        ("cast", |g| cast(g, catalog::triskelion(), &[])),
        ("put there", |g| enters(g, 0, catalog::triskelion())),
        ("a token", |g| {
            let model = ready(g, 1, catalog::triskelion());
            cast(g, catalog::cackling_counterpart(), &[perm(model)]);
            tokens(g, 0).last().copied().unwrap_or(model)
        }),
        ("a clone", |g| {
            let model = ready(g, 1, catalog::triskelion());
            cast_copy(g, catalog::clone_card(), model)
        }),
    ];
    for (how, path) in paths {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::hardened_scales());
        ready(&mut g, 0, catalog::simic_ascendancy());
        if how == "a token" {
            // Cackling Counterpart is for a creature of yours.
            let model = ready(&mut g, 0, catalog::triskelion());
            cast(&mut g, catalog::cackling_counterpart(), &[perm(model)]);
            let token = tokens(&g, 0)[0];
            assert_eq!(count(&g, token, CounterType::PlusOnePlusOne), 4, "{how}");
        } else {
            let id = path(&mut g);
            assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), 4, "{how}");
        }
        let ascendancy = of_name(&g, "Simic Ascendancy")[0];
        assert_eq!(count(&g, ascendancy, CounterType::Growth), 4, "{how}: heard as they are put on");
    }
}

/// CR 702.40a, 603.3: storm counts spells cast before it, copies and countered ones as they are.
#[test]
fn cr_702_40_what_storm_counts() {
    let mut g = pod(2);
    // Countered, but cast; a copy, and not.
    let it = announce(&mut g, 1, catalog::healing_salve(), &[FACE]);
    announce(&mut g, 0, catalog::counterspell(), &[perm(it)]);
    drain_stack(&mut g);
    cast(&mut g, catalog::pyromatics(), &[FACE]);
    let was = life(&g, 1);
    cast(&mut g, catalog::grapeshot(), &[FACE]);
    assert_eq!(was - life(&g, 1), 4, "the Salve, the Counterspell, Pyromatics, and itself");
}

/// A card foretold, suspended, plotted or cycled was not cast; it is once it is cast for it.
#[test]
fn cr_702_62_what_is_not_yet_cast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::young_pyromancer());
    let rift = hand(&mut g, 0, catalog::rift_bolt());
    act(&mut g, GameAction::Suspend { card_id: rift });
    let sorcery = hand(&mut g, 0, catalog::behold_the_multiverse());
    act(&mut g, GameAction::Foretell { card_id: sorcery });
    assert_eq!(tokens(&g, 0).len(), 0);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(tokens(&g, 0).len(), 1, "the last time counter");
    act(&mut g, GameAction::CastForetold { card_id: sorcery, target: None, additional_targets: vec![], mode: None, x_value: None });
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// CR 603.10a / 608.2h: what a copy was as it left is what is remembered of it, not the card in the graveyard.
#[test]
fn cr_603_10a_a_copy_is_remembered_as_one() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let clone = cast_copy(&mut g, catalog::clone_card(), wurm);
    let thrinax = cast(&mut g, catalog::infested_thrinax(), &[]);
    cast(&mut g, catalog::giant_growth(), &[perm(clone)]);
    destroy(&mut g, clone);
    assert_eq!(tokens(&g, 0).len(), 9, "6/4, and 3 more");
    destroy(&mut g, thrinax);
    assert_eq!(tokens(&g, 0).len(), 13, "itself too");
    let dungeon = ready(&mut g, 1, catalog::oubliette());
    destroy(&mut g, wurm);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), dungeon);
    assert!(!on_board(&g, angel));
    destroy(&mut g, copy);
    assert!(on_board(&g, angel) && tapped(&g, angel));
}

/// "When that creature dies this turn": its controller, power and mana value are those it died with (CR 608.2h). The creature is a
/// Clone of a Craw Wurm, seat 1's card under seat 0's control.
#[test]
fn cr_608_2h_when_that_creature_dies() {
    let set = |def: CardDefinition, x: Option<u32>| {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        g.active_player_idx = 1;
        script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
        let clone = cast_by(&mut g, 1, catalog::clone_card(), &[]);
        g.active_player_idx = 0;
        cast(&mut g, catalog::control_magic(), &[perm(clone)]);
        cast(&mut g, catalog::giant_growth(), &[perm(clone)]);
        announce_x(&mut g, 0, def, &[perm(clone)], x);
        drain_stack(&mut g);
        (g, clone)
    };
    let (mut g, clone) = set(catalog::searing_blood(), None);
    let was = [life(&g, 0), life(&g, 1)];
    destroy(&mut g, clone);
    assert_eq!([was[0] - life(&g, 0), was[1] - life(&g, 1)], [3, 0], "its controller's, not its owner's");

    let (mut g, clone) = set(catalog::virulent_wound(), None);
    destroy(&mut g, clone);
    assert_eq!([g.players[0].poison_counters, g.players[1].poison_counters], [1, 0]);

    let (mut g, clone) = set(catalog::burn_away(), None);
    bury(&mut g, 0, catalog::opt());
    bury(&mut g, 1, catalog::opt());
    destroy(&mut g, clone);
    let left: Vec<_> = g.players[0].graveyard.iter().map(|c| c.definition.name).filter(|&n| n != "Control Magic").collect();
    assert_eq!((left, g.players[1].graveyard.len()), (vec![], 2), "the Clone is in its owner's");

    let (mut g, clone) = set(catalog::end_blaze_epiphany(), Some(1));
    let library = g.players[0].library.len();
    destroy(&mut g, clone);
    assert_eq!(library - g.players[0].library.len(), 9, "a 9/7");

    let (mut g, clone) = set(catalog::rushed_rebirth(), None);
    let angel = g.add_card_to_library(0, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Search(Some(angel))]);
    destroy(&mut g, clone);
    assert!(on_board(&g, angel), "5 is less than 6: {}", asked(&g));
}

/// CR 603.10a / 113.1a: an ability lent to a creature looks back like a printed one: "whenever an artifact or creature you control is
/// put into a graveyard" counts the commander that has it, and what died beside it.
#[test]
fn cr_603_10a_a_lent_watcher_sees_its_own_death() {
    for (others, lost) in [(0, 1), (2, 3)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::agent_of_the_iron_throne());
        let commander = g.players[0].command[0].id;
        flood(&mut g, 0);
        let cast = GameAction::CastFromCommandZone {
            card_id: commander, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None,
        };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        for _ in 0..others {
            ready(&mut g, 0, catalog::grizzly_bears());
        }
        let was = life(&g, 1);
        if others == 0 {
            destroy(&mut g, commander);
        } else {
            self::cast(&mut g, catalog::wrath_of_god(), &[]);
        }
        assert_eq!(was - life(&g, 1), lost, "{others} beside it");
    }
}

/// CR 113.1a: "creatures you control have 'whenever you attack'" is each of them's.
#[test]
fn cr_113_1a_whenever_you_attack_lent() {
    use crabomination::card::{EventKind, EventScope, EventSpec, SelectionRequirement as R, StaticAbility, StaticEffect, TriggeredAbility};
    let gain = crabomination::effect::Effect::GainLife { who: crabomination::effect::Selector::You, amount: crabomination::effect::Value::ONE };
    let lent = TriggeredAbility { event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl), effect: gain };
    let banner = CardDefinition {
        name: "Banner",
        card_types: vec![crabomination::card::CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Creatures you control have \"Whenever you attack, you gain 1 life.\"",
            effect: StaticEffect::GrantTriggeredAbility { filter: R::Creature.and(R::ControlledByYou), ability: Box::new(lent) },
        }],
        ..Default::default()
    };
    let mut g = pod(2);
    ready(&mut g, 0, banner);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::hill_giant());
    let was = life(&g, 0);
    assert!(attack(&mut g, bears, 1));
    assert_eq!(life(&g, 0) - was, 2);
}
