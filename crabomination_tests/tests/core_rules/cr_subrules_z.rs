//! The two-hundred-twenty-ninth run, sixth part: subrules of 702 and 704 no
//! test had cited, and copies that change under their own effects.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::*;

fn tokens(g: &GameState, p: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == p).count()
}

fn life(g: &GameState, p: usize) -> i32 {
    g.players[p].life
}

fn grown(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

/// CR 702.4d — a first striker given double strike after its first damage deals
/// damage again; a plain creature given it then deals only the regular damage.
#[test]
fn cr_702_4d_double_strike_after_first_strike() {
    for (kws, want) in [(vec![Keyword::FirstStrike], 14), (vec![], 17)] {
        let mut g = game(2);
        let a = g.add_card_to_battlefield(0, body("Striker", 3, 3, kws));
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let quick = g.add_card_to_battlefield(0, body("Quick", 0, 1, vec![Keyword::FirstStrike]));
        attack(&mut g, &[a, quick], 1);
        step_to(&mut g, TurnStep::FirstStrikeDamage);
        let rage = g.add_card_to_hand(0, catalog::temur_battle_rage());
        fund(&mut g, 0);
        assert!(act(&mut g, 0, plain(rage, perm(a))));
        drain_stack(&mut g);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(life(&g, 1), want);
    }
}

/// CR 702.29d — "whenever you cycle or discard a card" hears a cycled card once.
#[test]
fn cr_702_29d_cycle_or_discard_is_one_trigger() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::drake_haven());
    let id = g.add_card_to_hand(0, catalog::street_wraith());
    script(&mut g, vec![DecisionAnswer::Bool(true); 3]);
    assert!(go(&mut g, 0, GameAction::Cycle { card_id: id, x_value: None }));
    assert_eq!(tokens(&g, 0), 1);
}

/// CR 702.54b — bloodthirst X counts all the damage the opponents were dealt.
#[test]
fn cr_702_54b_bloodthirst_x() {
    let mut g = game(3);
    for p in [1, 2] {
        play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(p)));
    }
    let id = play(&mut g, 0, catalog::petrified_wood_kin(), None);
    assert_eq!(pt(&g, id), (9, 9));
}

/// CR 702.64b — absorb prevents that much from each source, each time.
#[test]
fn cr_702_64b_absorb_from_each_source() {
    let mut g = game(2);
    let sliver = g.add_card_to_battlefield(1, catalog::lymph_sliver());
    let raiders = [0, 0].map(|_| g.add_card_to_battlefield(0, body("Raider", 2, 2, vec![])));
    attack(&mut g, &raiders, 1);
    block(&mut g, &[(sliver, raiders[0])]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(sliver).unwrap().damage, 1);
    play(&mut g, 0, catalog::shock(), perm(sliver));
    assert_eq!(g.battlefield_find(sliver).unwrap().damage, 2);
}

/// CR 702.138c — escapes with counters: from hand none, by escaping two, blinked
/// after that none.
#[test]
fn cr_702_138c_escapes_with_counters() {
    let mut g = game(2);
    let plainly = play(&mut g, 0, catalog::woe_strider(), None);
    assert_eq!(grown(&g, plainly), 0);
    let id = g.add_card_to_graveyard(0, catalog::woe_strider());
    let exile_cards: Vec<CardId> = (0..4).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    assert!(go(
        &mut g,
        0,
        GameAction::CastEscape { card_id: id, exile_cards, target: None, additional_targets: vec![], mode: None, x_value: None }
    ));
    assert_eq!(grown(&g, id), 2);
    play(&mut g, 0, catalog::cloudshift(), perm(id));
    assert_eq!(grown(&g, id), 0);
}

/// CR 702.149c — "when this creature trains" needs a counter actually put.
#[test]
fn cr_702_149c_training_that_puts_no_counter() {
    for locked in [false, true] {
        let mut g = game(2);
        if locked {
            g.add_card_to_battlefield(1, catalog::solemnity());
        }
        let savior = g.add_card_to_battlefield(0, catalog::savior_of_ollenbock());
        let big = g.add_card_to_battlefield(0, catalog::serra_angel());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        attack(&mut g, &[savior, big], 1);
        drain_stack(&mut g);
        assert_eq!((grown(&g, savior), exiled(&g, bear)), (u32::from(!locked), !locked));
    }
}

/// CR 702.16p — Benevolent Blessing's own controller's Auras and Equipment stay.
#[test]
fn cr_702_16p_benevolent_blessing_spares_what_is_attached() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mine = play(&mut g, 0, catalog::holy_strength(), perm(bear));
    let theirs = play(&mut g, 1, catalog::pacifism(), perm(bear));
    script(&mut g, vec![DecisionAnswer::Color(crabomination::mana::Color::White)]);
    let blessing = play(&mut g, 0, catalog::benevolent_blessing(), perm(bear));
    assert!(on_board(&g, mine) && on_board(&g, blessing) && !on_board(&g, theirs));
    let late = g.add_card_to_hand(0, catalog::holy_strength());
    assert!(!go(&mut g, 0, plain(late, perm(bear))));
}

/// CR 704.5k — the world rule: the newer world enchantment stays, whoever's.
#[test]
fn cr_704_5k_the_world_rule() {
    let mut g = game(2);
    let plane = play(&mut g, 0, catalog::living_plane(), None);
    let sphere = play(&mut g, 1, catalog::gravity_sphere(), None);
    assert!(!on_board(&g, plane) && on_board(&g, sphere));
    assert!(buried(&g, 0, plane));
}

/// CR 702.10c / 613 — Concordant Crossroads lets a fresh creature tap for its
/// ability.
#[test]
fn cr_702_10c_haste_lets_it_tap() {
    for fast in [false, true] {
        let mut g = game(2);
        if fast {
            g.add_card_to_battlefield(1, catalog::concordant_crossroads());
        }
        let elf = play(&mut g, 0, catalog::llanowar_elves(), None);
        assert_eq!(act(&mut g, 0, ability(elf, 0, None)), fast);
    }
}

/// CR 702.33g — a kicked Jilt has a second target; unkicked it has one.
#[test]
fn cr_702_33g_kicked_targets() {
    let mut g = game(2);
    let [a, b] = [0, 0].map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears()));
    let id = g.add_card_to_hand(0, catalog::jilt());
    assert!(go(
        &mut g,
        0,
        GameAction::CastSpellKicked {
            card_id: id,
            target: perm(a),
            additional_targets: vec![Target::Permanent(b)],
            mode: None,
            x_value: None
        }
    ));
    assert!(held(&g, 1, a) && !on_board(&g, b));
}

/// CR 707.2 / 611.2a — Mirage Mirror as a creature hit by Turn to Frog, then
/// itself again at end of turn: no longer a creature, and its own ability back.
#[test]
fn cr_707_4_mirage_mirror_reverts() {
    let mut g = game(2);
    let mirror = g.add_card_to_battlefield(0, catalog::mirage_mirror());
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
    assert!(go(&mut g, 0, ability(mirror, 0, perm(angel))));
    assert_eq!(pt(&g, mirror), (4, 4));
    play(&mut g, 0, catalog::holy_strength(), perm(mirror));
    assert_eq!(pt(&g, mirror), (5, 6));
    step_to(&mut g, TurnStep::Upkeep);
    let name = g.battlefield_find(mirror).unwrap().definition.name;
    assert_eq!(name, "Mirage Mirror");
    assert!(!g.battlefield.iter().any(|c| c.definition.name == "Holy Strength"), "it falls off");
    main_of(&mut g, 0);
    assert!(go(&mut g, 0, ability(mirror, 0, perm(angel))));
}

/// CR 707.2c / 613.2a — Metamorphic Alteration locks what it copies: the model
/// growing or leaving changes nothing.
#[test]
fn cr_707_2c_metamorphic_alteration_locks_its_model() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Cards(vec![angel])]);
    play(&mut g, 0, catalog::metamorphic_alteration(), perm(bear));
    assert_eq!(pt(&g, bear), (4, 4));
    play(&mut g, 1, catalog::murder(), perm(angel));
    assert_eq!(pt(&g, bear), (4, 4));
    assert!(has(&g, bear, &Keyword::Flying));
}

/// CR 603.7 / 111.7 — Dance of Many: the token gone, the enchantment goes; the
/// enchantment gone, the token is exiled.
#[test]
fn cr_607_2_dance_of_many_and_its_token() {
    for enchantment in [false, true] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::serra_angel());
        let dance = play(&mut g, 0, catalog::dance_of_many(), None);
        assert_eq!(tokens(&g, 0), 1);
        if enchantment {
            play(&mut g, 1, catalog::disenchant(), perm(dance));
        } else {
            let token = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
            play(&mut g, 1, catalog::murder(), perm(token));
        }
        assert_eq!((tokens(&g, 0), on_board(&g, dance)), (0, false));
    }
}

/// CR 614.12 — Mystic Reflection covers every creature of one batch: two Soldiers
/// enter as the chosen Angel.
#[test]
fn cr_614_12_mystic_reflection_on_two_tokens() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    play(&mut g, 0, catalog::mystic_reflection(), perm(angel));
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Serra Angel").count(), 2);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Serra Angel").count(), 3, "only the next batch");
}

/// CR 101.2 / 601.3 — Eidolon of Rhetoric counts itself: cast, it is its
/// controller's one spell.
#[test]
fn cr_101_2_eidolon_of_rhetoric_counts_its_own_cast() {
    let mut g = game(2);
    play(&mut g, 0, catalog::eidolon_of_rhetoric(), None);
    let id = g.add_card_to_hand(0, catalog::ornithopter());
    assert!(!go(&mut g, 0, plain(id, None)));
    let id = g.add_card_to_hand(1, catalog::ornithopter());
    assert!(go(&mut g, 1, plain(id, None)));
}

/// CR 615.1 / 704.4 — Tajic: noncombat damage to your other creatures is
/// prevented, to him it isn't, and it is all dealt before he dies.
#[test]
fn cr_615_1_tajic_shields_the_others() {
    let mut g = game(2);
    g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()]);
    let tajic = g.add_card_to_battlefield(0, catalog::tajic_legions_edge());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 1, catalog::pyroclasm(), None);
    assert!(on_board(&g, bear) && !on_board(&g, tajic));
}

/// CR 607.2 — Soul Foundry's X is the exiled card's mana value.
#[test]
fn cr_607_2_soul_foundry() {
    let mut g = game(2);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![bear])]);
    let foundry = play(&mut g, 0, catalog::soul_foundry(), None);
    assert!(exiled(&g, bear));
    let make = |x| GameAction::ActivateAbility {
        card_id: foundry,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: Some(x),
        mode: None,
    };
    pool(&mut g, 0, 0, 2);
    assert!(act(&mut g, 0, make(2)));
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0), g.players[0].mana_pool.total()), (1, 0));
}

/// CR 603.2 / 707.2 — Mimic Vat hears a stolen creature die, and its token goes
/// at the next end step.
#[test]
fn cr_607_2a_mimic_vat() {
    let mut g = game(2);
    let vat = g.add_card_to_battlefield(0, catalog::mimic_vat());
    let [a, b] = [catalog::serra_angel(), catalog::grizzly_bears()].map(|d| g.add_card_to_battlefield(1, d));
    script(&mut g, vec![DecisionAnswer::Bool(true); 2]);
    play(&mut g, 0, catalog::murder(), perm(a));
    assert!(exiled(&g, a));
    play(&mut g, 0, catalog::murder(), perm(b));
    assert!(exiled(&g, b) && buried(&g, 1, a), "the old one goes to its owner's graveyard");
    assert!(go(&mut g, 0, ability(vat, 0, None)));
    let token = g.battlefield.iter().find(|c| c.is_token).expect("a Bear").id;
    assert!(has(&g, token, &Keyword::Haste));
    step_to(&mut g, TurnStep::Upkeep);
    assert_eq!(tokens(&g, 0), 0);
}
