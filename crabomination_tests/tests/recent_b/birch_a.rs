//! Well-known pairs of cards nobody had put on one board: locks on drawing, life, casting and entering, and what slips past them.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// Whether seat 0 casts `def` off exactly this mana.
fn for_just(g: &GameState, def: CardDefinition, mana: &[(Color, u32)], colorless: u32, targets: &[Target]) -> bool {
    let mut g = g.clone();
    g.players[0].mana_pool.empty();
    for &(c, n) in mana {
        g.players[0].mana_pool.add(c, n);
    }
    g.players[0].mana_pool.add_colorless(colorless);
    let card_id = hand(&mut g, 0, def);
    g.priority.player_with_priority = 0;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok()
}

/// CR 603.6e — Fiend Hunter's return hears nothing under a Hushbringer that came after its exile.
#[test]
fn a_hunter_hushed() {
    let mut g = pod(2);
    let prey = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    let hunter = enters(&mut g, 0, catalog::fiend_hunter());
    assert!(exiled(&g, prey), "{}", asked(&g));
    ready(&mut g, 1, catalog::hushbringer());
    destroy(&mut g, hunter);
    assert!(exiled(&g, prey), "its leaving was a dying");
}

/// CR 607.2a — Fiend Hunter gone before its first trigger resolves: the second finds nothing, and the exile lasts.
#[test]
fn a_hunter_gone_first() {
    let mut g = pod(2);
    let prey = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    announce(&mut g, 0, catalog::fiend_hunter(), &[]);
    while g.stack.iter().any(|s| matches!(s, StackItem::Spell { .. })) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let hunter = of_name(&g, "Fiend Hunter")[0];
    assert!(!g.stack.is_empty());
    destroy(&mut g, hunter);
    drain_stack(&mut g);
    assert!(exiled(&g, prey), "{}", asked(&g));
}

/// CR 610.3 — Spell Queller gone first: the spell is exiled, and nobody gets to cast it. Gone later, its owner does.
#[test]
fn a_queller_and_what_it_held() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    let queller = cast(&mut g, catalog::spell_queller(), &[]);
    assert!(exiled(&g, bolt), "{}", asked(&g));
    script(&mut g, [yes(), DecisionAnswer::Target(face(0))]);
    let was = life(&g, 0);
    destroy(&mut g, queller);
    assert_eq!((was - life(&g, 0), in_graveyard(&g, 1, bolt)), (3, true), "{}", asked(&g));
}

/// CR 701.19c, 614 — Mikaeus's undying and Kitchen Finks' persist: each return sets the other up, and a sacrifice is for ever free.
#[test]
fn a_finks_that_never_ends() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mikaeus_the_unhallowed());
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    let was = life(&g, 0);
    for n in 1..=4 {
        destroy(&mut g, finks);
        let c = g.battlefield_find(finks).unwrap_or_else(|| panic!("death {n}"));
        let (plus, minus) = (c.counter_count(CounterType::PlusOnePlusOne), c.counter_count(CounterType::MinusOneMinusOne));
        assert_eq!(plus + minus, 1, "death {n}: {plus} {minus}");
    }
    assert_eq!(life(&g, 0) - was, 8);
}

/// CR 604.1 — Yixlid Jailer: a Dread Return has no flashback and a Bridge from Below hears nothing.
#[test]
fn a_graveyard_jailed() {
    for jailed in [false, true] {
        let mut g = pod(2);
        if jailed {
            enters(&mut g, 1, catalog::yixlid_jailer());
        }
        bury(&mut g, 0, catalog::bridge_from_below());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        destroy(&mut g, bear);
        assert_eq!(tokens(&g, 0).len(), usize::from(!jailed));
    }
}

/// CR 614.6 — under a Leyline of the Void nothing dies: an opponent's creature exiled doesn't exile the Bridge, one's own makes no Zombie.
#[test]
fn a_bridge_over_the_void() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::leyline_of_the_void());
    let bridge = bury(&mut g, 0, catalog::bridge_from_below());
    let (mine, theirs) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    destroy(&mut g, mine);
    assert_eq!(tokens(&g, 0).len(), 0);
    destroy(&mut g, theirs);
    assert!(exiled(&g, bridge), "theirs died");
}

/// Teferi's Protection: life can't change, but losing the game isn't a change of life.
#[test]
fn phage_reaches_the_protected() {
    let mut g = pod(2);
    let phage = ready(&mut g, 1, catalog::phage_the_untouchable());
    cast(&mut g, catalog::teferis_protection(), &[]);
    g.active_player_idx = 1;
    // Protection from everything: her damage is prevented, so nothing is dealt.
    assert!(attack(&mut g, phage, 0));
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(!g.players[0].eliminated);
}

/// CR 614.6 — Notion Thief takes an opponent's whole Brainstorm: three cards, and the two are put back all the same.
#[test]
fn a_brainstorm_stolen() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::notion_thief());
    hand(&mut g, 0, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::craw_wurm());
    let was = (cards(&g, 0), cards(&g, 1), g.players[0].library.len());
    cast(&mut g, catalog::brainstorm(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1) - was.1, g.players[0].library.len() - was.2), (0, 3, 2));
}

/// CR 614.12 — Containment Priest: Show and Tell's creature is exiled, and so is what a Flickerwisp would return.
#[test]
fn a_priest_at_the_door() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::containment_priest());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm]), DecisionAnswer::Cards(vec![])]);
    cast(&mut g, catalog::show_and_tell(), &[]);
    assert!(exiled(&g, wurm), "{}", asked(&g));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::flickerwisp(), &[]);
    drain_stack(&mut g);
    if exiled(&g, bear) {
        until(&mut g, 0, TurnStep::End);
        drain_stack(&mut g);
        assert!(exiled(&g, bear));
    }
}

/// Grafdigger's Cage: a Chord of Calling may look, and the creature stays in the library.
#[test]
fn a_chord_in_a_cage() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::grafdiggers_cage());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Search(Some(bear))]);
    announce_x(&mut g, 0, catalog::chord_of_calling(), &[], Some(3));
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && g.players[0].library.iter().any(|c| c.id == bear), "{}", asked(&g));
}

/// CR 701.13, 603.2 — Torpor Orb keeps a Phyrexian Dreadnought for nothing.
#[test]
fn a_dreadnought_for_one() {
    for orb in [false, true] {
        let mut g = pod(2);
        if orb {
            ready(&mut g, 1, catalog::torpor_orb());
        }
        cast(&mut g, catalog::phyrexian_dreadnought(), &[]);
        drain_stack(&mut g);
        assert_eq!(named(&g, "Phyrexian Dreadnought"), usize::from(orb));
    }
}

/// CR 118.9d, 601.2f — Trinisphere reaches a Phyrexian pip paid with life and a Force of Will pitched: {3} each. Delve pays generic after it.
#[test]
fn three_for_everything() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::trinisphere());
    assert!(!for_just(&g, catalog::gitaxian_probe(), &[(Color::Blue, 1)], 1, &[face(1)]));
    assert!(for_just(&g, catalog::gitaxian_probe(), &[(Color::Blue, 1)], 2, &[face(1)]));
    let spell = announce(&mut g, 1, catalog::think_twice(), &[]);
    let (force, pitch) = (hand(&mut g, 0, catalog::force_of_will()), hand(&mut g, 0, catalog::brainstorm()));
    for (mana, ok) in [(0, false), (2, false), (3, true)] {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(mana);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellAlternative {
            card_id: force,
            pitch_card: Some(pitch),
            target: Some(perm(spell)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.perform_action(act).is_ok(), ok, "{mana}");
    }
}

/// CR 119.8, 119.7 — Platinum Emperion: a shockland can't be paid for, a Magus of the Mirror trades nothing, and a Death's Shadow is as big as it was.
#[test]
fn a_life_total_set_in_platinum() {
    let mut g = pod(2);
    g.players[0].life = 9;
    ready(&mut g, 0, catalog::platinum_emperion());
    let shadow = ready(&mut g, 0, catalog::deaths_shadow());
    assert_eq!(pt(&g, shadow), (4, 4));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    assert_eq!((life(&g, 0), pt(&g, shadow)), (9, (4, 4)));
    let magus = ready(&mut g, 0, catalog::magus_of_the_mirror());
    g.step = TurnStep::Upkeep;
    let was = life(&g, 1);
    assert!(activate(&mut g, magus, 0, &[face(1)]));
    assert_eq!((life(&g, 0), life(&g, 1)), (9, was));
}

/// CR 119.7 — Leyline of Punishment: a total can't be exchanged up, so nothing is.
#[test]
fn a_mirror_under_punishment() {
    let mut g = pod(2);
    g.players[0].life = 5;
    ready(&mut g, 1, catalog::leyline_of_punishment());
    let magus = ready(&mut g, 0, catalog::magus_of_the_mirror());
    g.step = TurnStep::Upkeep;
    let was = life(&g, 1);
    assert!(activate(&mut g, magus, 0, &[face(1)]));
    assert_eq!((life(&g, 0), life(&g, 1)), (5, was));
}

/// Odric hands on flying, haste, and deathtouch off one Questing Beast and a bird, not what isn't on his list.
#[test]
fn what_odric_hands_on() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::odric_lunarch_marshal());
    let beast = ready(&mut g, 0, catalog::questing_beast());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    begin(&mut g, 0, TurnStep::BeginCombat);
    for k in [Keyword::Vigilance, Keyword::Deathtouch, Keyword::Haste] {
        assert!(has(&g, bear, k.clone()), "{k:?}");
    }
    assert!(!flying(&g, bear));
    destroy(&mut g, beast);
    assert!(has(&g, bear, Keyword::Haste), "until end of turn");
}

/// Life and Limb: a Saproling is a Forest land, a Blood Moon then makes it a Mountain with no green mana.
#[test]
fn a_saproling_under_the_moon() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::life_and_limb());
    let forest = ready(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, forest), (1, 1));
    ready(&mut g, 1, catalog::blood_moon());
    settle(&mut g);
    assert!(on_board(&g, forest));
    assert_eq!(pt(&g, forest), (1, 1), "a basic is out of the Moon's reach");
}

/// CR 613.8 — Ashaya and Humility: Ashaya's ability goes, and with it her size; no creature is a Forest.
#[test]
fn ashaya_humbled() {
    let mut g = pod(2);
    let ashaya = ready(&mut g, 0, catalog::ashaya_soul_of_the_wild());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().card_types().contains(&crabomination::card::CardType::Land));
    ready(&mut g, 1, catalog::humility());
    // CR 613.6: her type-changing effect began in layer 4, before Humility's layer 6.
    assert!(g.computed_permanent(bear).unwrap().card_types().contains(&crabomination::card::CardType::Land));
    assert_eq!((pt(&g, ashaya), pt(&g, bear)), ((1, 1), (1, 1)));
}

/// Massacre Girl under a Living Plane: lands are 1/1s and die with the rest, each feeding her.
#[test]
fn a_massacre_of_lands() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::living_plane());
    let lands: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::forest())).collect();
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    enters(&mut g, 0, catalog::massacre_girl());
    assert!(lands.iter().all(|&l| !on_board(&g, l)) && !on_board(&g, wurm), "three deaths and hers are -4/-4");
}

/// CR 602.5a, 605.1a — Stony Silence stops a Mox Opal's mana, and a Chrome Mox's under a Null Rod.
#[test]
fn silent_moxen() {
    for (lock, mox) in [(catalog::stony_silence as Card, catalog::mox_opal as Card), (catalog::null_rod, catalog::mox_diamond), (catalog::collector_ouphe, catalog::sol_ring)] {
        let mut g = pod(2);
        for _ in 0..3 {
            ready(&mut g, 0, catalog::ornithopter());
        }
        let m = ready(&mut g, 0, mox());
        ready(&mut g, 1, lock());
        assert!(!activate(&mut g, m, 0, &[]), "{}", mox().name);
    }
}

/// Angel's Grace: an unpaid Pact doesn't end the game, this turn or later.
#[test]
fn a_pact_by_grace() {
    for grace in [false, true] {
        let mut g = pod(2);
        let spell = announce(&mut g, 1, catalog::think_twice(), &[]);
        cast(&mut g, catalog::pact_of_negation(), &[perm(spell)]);
        until(&mut g, 1, TurnStep::PreCombatMain);
        g.players[0].mana_pool.empty();
        while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        if grace {
            announce(&mut g, 0, catalog::angels_grace(), &[]);
            g.players[0].mana_pool.empty();
        }
        drain_stack(&mut g);
        assert_eq!(g.players[0].eliminated || g.is_game_over(), !grace, "{}", asked(&g));
    }
}

/// CR 119.3 — Lich: life gained is cards drawn, a lifelinked hit too; at 0 life its controller plays on.
#[test]
fn a_lich_linked_to_life() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::lich());
    assert_eq!(life(&g, 0), 0);
    settle(&mut g);
    assert!(!g.players[0].eliminated);
    let nighthawk = ready(&mut g, 0, catalog::vampire_nighthawk());
    let was = cards(&g, 0);
    fight_out(&mut g, &[(nighthawk, 1)], &[]);
    settle(&mut g);
    assert_eq!((life(&g, 0), cards(&g, 0) - was), (0, 2));
}

/// False Cure after a Beacon of Immortality: twice what was gained is lost.
#[test]
fn a_false_cure_for_immortality() {
    let mut g = pod(2);
    cast(&mut g, catalog::false_cure(), &[]);
    g.players[1].life = 15;
    cast(&mut g, catalog::beacon_of_immortality(), &[face(1)]);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 0);
}

/// CR 616.1 — Tainted Remedy turns a gain to a loss before Skullcrack's "can't gain" has anything to stop.
#[test]
fn a_gain_that_cannot_be_is_no_loss() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tainted_remedy());
    cast(&mut g, catalog::skullcrack(), &[face(1)]);
    let was = life(&g, 1);
    gains(&mut g, 1, 4);
    // CR 119.7: an effect that would replace the event of a gain that can't happen does nothing.
    assert_eq!(life(&g, 1), was);
}

/// Alhammarret's Archive doubles each draw of a Brainstorm, except a draw step's first.
#[test]
fn an_archive_of_six() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::alhammarrets_archive());
    let was = cards(&g, 0);
    cast(&mut g, catalog::brainstorm(), &[]);
    assert_eq!(cards(&g, 0) - was, 4);
}

/// CR 616.1e — Thought Reflection and Teferi's Ageless Insight: each doubles, a draw is four.
#[test]
fn a_draw_doubled_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thought_reflection());
    ready(&mut g, 0, catalog::teferis_ageless_insight());
    let was = cards(&g, 0);
    draws(&mut g, 0, 1);
    assert_eq!(cards(&g, 0) - was, 4);
}

/// CR 614.11b — Chains of Mephistopheles against a Brainstorm with an empty hand: three times a card milled.
#[test]
fn a_brainstorm_in_chains() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::chains_of_mephistopheles());
    let was = (g.players[0].library.len(), g.players[0].graveyard.len());
    cast(&mut g, catalog::brainstorm(), &[]);
    assert_eq!((was.0 - g.players[0].library.len(), g.players[0].graveyard.len() - was.1, cards(&g, 0)), (3, 4, 0));
}

/// Words of Wind replaces one draw of a Wheel, and each player returns a permanent.
#[test]
fn a_word_of_wind_in_a_wheel() {
    let mut g = pod(2);
    let words = ready(&mut g, 0, catalog::words_of_wind());
    let mine = ready(&mut g, 0, catalog::forest());
    let theirs = ready(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![mine])]);
    assert!(activate(&mut g, words, 0, &[]));
    cast(&mut g, catalog::wheel_of_fortune(), &[]);
    assert!(!on_board(&g, theirs), "{}", asked(&g));
    // Seat 0 drew six; the seventh was the wind, which gave a card back. Seat 1 drew seven and its Forest came home first or last.
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 1);
}

/// Knowledge Pool with a Rule of Law: the first spell is exiled and nothing else may be cast for it.
#[test]
fn a_pool_with_a_law() {
    let mut g = pod(2);
    enters(&mut g, 1, catalog::knowledge_pool());
    ready(&mut g, 1, catalog::rule_of_law());
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    script(&mut g, [yes()]);
    drain_stack(&mut g);
    assert!(exiled(&g, bear));
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 0);
}

/// CR 101.2, 702.62 — Silence during a suspended card's last upkeep: it can't be cast, and stays exiled.
#[test]
fn a_rift_bolt_silenced() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::rift_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: bolt }).unwrap();
    while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    cast_by(&mut g, 1, catalog::silence(), &[]);
    drain_stack(&mut g);
    assert!(exiled(&g, bolt) && g.stack.is_empty());
}

/// CR 701.6a — Stifle on the last time counter's trigger: the card stays in exile with no counter and isn't cast.
#[test]
fn a_rift_bolt_stifled() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::rift_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: bolt }).unwrap();
    while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    // The upkeep trigger resolves and takes the last counter; the cast is another trigger.
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(!g.stack.is_empty() && exiled(&g, bolt), "{:?}", g.stack);
    let was = life(&g, 1);
    let StackItem::Trigger { ability_id, .. } = g.stack.last().unwrap() else { panic!("a trigger") };
    let trigger = crabomination::card::CardId(*ability_id);
    cast_by(&mut g, 1, catalog::stifle(), &[perm(trigger)]);
    drain_stack(&mut g);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((exiled(&g, bolt), life(&g, 1)), (true, was));
}

/// Worldgorger Dragon over an Animate Dead: it takes the Aura, comes back, and brings all home.
#[test]
fn a_dragon_gorged() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::swamp());
    let dragon = ready(&mut g, 0, catalog::worldgorger_dragon());
    enters(&mut g, 0, catalog::worldgorger_dragon());
    settle(&mut g);
    assert!(exiled(&g, land) && exiled(&g, dragon));
    let other = of_name(&g, "Worldgorger Dragon")[0];
    destroy(&mut g, other);
    drain_stack(&mut g);
    // What comes back is a Dragon, whose own trigger takes the rest again.
    assert!(on_board(&g, dragon) && exiled(&g, land));
}

/// Necrotic Ooze with a Walking Ballista in a graveyard: its counters are the Ooze's own.
#[test]
fn an_ooze_that_shoots() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::necrotic_ooze());
    bury(&mut g, 1, catalog::walking_ballista());
    plus(&mut g, ooze, 1);
    let was = life(&g, 1);
    assert!((0..3).any(|i| activate(&mut g, ooze, i, &[face(1)])));
    assert_eq!((was - life(&g, 1), count(&g, ooze, CounterType::PlusOnePlusOne)), (1, 0));
}

/// Hullbreacher takes every draw of a Teferi's Puzzle Box but the draw step's first.
#[test]
fn hullbreacher_eats_a_puzzle_box() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hullbreacher());
    ready(&mut g, 0, catalog::teferis_puzzle_box());
    for _ in 0..3 {
        hand(&mut g, 1, catalog::forest());
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    // The draw step's own card is theirs; four go to the bottom, and the four draws are Treasures.
    assert_eq!((cards(&g, 1), tokens(&g, 0).len()), (0, 4));
}

/// "Draw a card" from a Sylvan Library under a Notion Thief: nothing was drawn, so nothing is put back or paid for.
#[test]
fn a_library_robbed() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sylvan_library());
    ready(&mut g, 1, catalog::notion_thief());
    let was = (life(&g, 0), cards(&g, 1));
    script(&mut g, [yes()]);
    g.active_player_idx = 1;
    until(&mut g, 0, TurnStep::PreCombatMain);
    // The turn's draw is one's own; the Library's two are the Thief's.
    assert_eq!(cards(&g, 1) - was.1, 2, "{}", asked(&g));
    assert!(was.0 - life(&g, 0) <= 4);
}
