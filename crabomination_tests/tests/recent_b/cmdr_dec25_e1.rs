//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 1.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

fn until_eot(g: &mut GameState, id: CardId, seat: usize, keyword: Keyword) {
    let grant = Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::EndOfTurn };
    resolve(g, &grant, id, seat);
}

/// CR 608.2d — "your choice of", "tap or untap" and "loses A or B" name no
/// mode: they are chosen as the ability resolves.
#[test]
fn choices_made_on_resolution_are_no_modes() {
    let mut g = pod(2);
    let puppeteer = ready(&mut g, 0, catalog::puppeteer());
    let theirs = ready(&mut g, 0, bear());
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    assert!(activate(&mut g, puppeteer, 0, &[perm(theirs)]));
    assert!(!tapped(&g, theirs), "Puppeteer untaps a tapped creature");

    let mut g = pod(2);
    let avenger = ready(&mut g, 0, catalog::lunar_avenger());
    g.battlefield_find_mut(avenger).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    script(&mut g, [DecisionAnswer::Amount(2)]);
    assert!(activate(&mut g, avenger, 0, &[]));
    assert!(has(&g, avenger, Keyword::Haste) && !has(&g, avenger, Keyword::Flying));

    let mut g = pod(2);
    let urborg = ready(&mut g, 0, catalog::urborg());
    let king = ready(&mut g, 1, catalog::solkanar_the_swamp_king());
    until_eot(&mut g, king, 1, Keyword::FirstStrike);
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, urborg, 1, &[perm(king)]));
    let kws = g.computed_permanent(king).unwrap().keywords().to_vec();
    assert!(kws.contains(&Keyword::FirstStrike) && !kws.iter().any(|k| matches!(k, Keyword::Landwalk(_))));
}

/// Oath of Kaya answers once for each planeswalker attacked (CR 603.2c).
#[test]
fn oath_of_kaya_counts_the_attacked_planeswalkers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::oath_of_kaya());
    let walkers = [catalog::vraska_relic_seeker(), catalog::elspeth_undaunted_hero()].map(|w| ready(&mut g, 0, w));
    let mut attacks = Vec::new();
    for walker in [walkers[0], walkers[1], walkers[1]] {
        attacks.push(Attack { attacker: ready(&mut g, 1, bear()), target: AttackTarget::Planeswalker(walker) });
    }
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(attacks)).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (24, 16));
}

/// Two activations of Frenetic Sliver's ability flip one coin: the Sliver is
/// gone by the second (Zndrsplt draws for each flip won).
#[test]
fn frenetic_sliver_flips_only_while_it_is_there() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::zndrsplt_eye_of_wisdom());
    let sliver = ready(&mut g, 0, catalog::frenetic_sliver());
    script(&mut g, [yes(), yes()]);
    for _ in 0..2 {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: sliver,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
    }
    drain_stack(&mut g);
    assert!(exiled(&g, sliver));
    assert_eq!(cards(&g, 0), 1);
}

/// CR 613.4a — Kolaghan Forerunners's power is a characteristic-defining
/// ability: an effect that sets it wins.
#[test]
fn kolaghan_forerunners_power_is_defined_not_a_bonus() {
    let mut g = pod(2);
    let forerunners = ready(&mut g, 0, catalog::kolaghan_forerunners());
    ready(&mut g, 0, bear());
    assert_eq!(pt(&g, forerunners), (2, 3));
    cast(&mut g, catalog::square_up(), &[perm(forerunners)]);
    assert_eq!(pt(&g, forerunners), (4, 4));
}

/// Brink of Disaster destroys the permanent that became tapped, even if the
/// Aura enchants another by then.
#[test]
fn brink_of_disaster_destroys_what_became_tapped() {
    let mut g = pod(2);
    let [first, second] = [(); 2].map(|()| ready(&mut g, 1, bear()));
    let aura = ready(&mut g, 0, catalog::brink_of_disaster());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(first);
    let ctx = EffectContext::for_ability(aura, 0, Some(perm(first)));
    let ev = g.resolve_effect(&Effect::Tap { what: Selector::Target(0) }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(second);
    drain_stack(&mut g);
    assert!(!on_board(&g, first) && on_board(&g, second));
}

/// "Any number of untapped creatures you control" includes a vigilant attacker itself.
#[test]
fn an_untapped_attacker_taps_for_its_own_ability() {
    for (def, after) in [
        (catalog::ledev_champion(), (3, 3)),
        (catalog::siege_striker(), (2, 2)),
        (catalog::orphans_of_the_wheat(), (3, 2)),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        until_eot(&mut g, id, 0, Keyword::Vigilance);
        script(&mut g, [DecisionAnswer::Cards(vec![id])]);
        assert!(attack(&mut g, id, 1));
        assert!(tapped(&g, id), "{name}");
        assert_eq!(pt(&g, id), after, "{name}");
    }
}

/// Dryad Greenseeker: a land you choose not to reveal stays on top.
#[test]
fn dryad_greenseeker_may_leave_the_land() {
    let mut g = pod(2);
    let dryad = ready(&mut g, 0, catalog::dryad_greenseeker());
    let top = on_top(&mut g, 0, catalog::forest());
    g.players[0].wants_ui = true;
    assert!(activate(&mut g, dryad, 0, &[]));
    g.submit_decision(DecisionAnswer::Search(None)).unwrap();
    assert_eq!(g.players[0].library[0].id, top);
    assert_eq!(cards(&g, 0), 0);
}

/// Tenth District Hero becomes a creature named Mileva, the Stalwart.
#[test]
fn tenth_district_hero_takes_milevas_name() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::tenth_district_hero());
    for ability in catalog::tenth_district_hero().activated_abilities {
        resolve(&mut g, &ability.effect, hero, 0);
    }
    assert_eq!(named(&g, "Mileva, the Stalwart"), 1);
}

/// Aether Rift asks nobody for 5 life over a discarded land.
#[test]
fn aether_rift_offers_the_payment_only_over_a_creature() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::aether_rift());
    let land = hand(&mut g, 0, catalog::island());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert!(in_graveyard(&g, 0, land));
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 20));
}

/// CR 707.2 — a token copy that "gains haste" doesn't hand it to its own copies.
#[test]
fn haste_a_token_copy_gains_is_not_copiable() {
    let felhide = match catalog::felhide_spiritbinder().triggered_abilities.remove(0).effect {
        Effect::MayPay { body, .. } => *body,
        other => panic!("{other:?}"),
    };
    let rows = [
        (catalog::felhide_spiritbinder(), felhide),
        (
            catalog::saheeli_the_suns_brilliance(),
            catalog::saheeli_the_suns_brilliance().activated_abilities.remove(0).effect,
        ),
        (
            catalog::gray_and_adira_forever_joined(),
            catalog::gray_and_adira_forever_joined().triggered_abilities.remove(0).effect,
        ),
    ];
    for (def, effect) in rows {
        let name = def.name;
        let mut g = pod(2);
        let source = ready(&mut g, 0, def);
        let copied = ready(&mut g, 0, bear());
        g.resolve_effect(&effect, &EffectContext::for_ability(source, 0, Some(perm(copied)))).unwrap();
        let token = tokens(&g, 0)[0];
        assert!(has(&g, token, Keyword::Haste), "{name}");
        cast(&mut g, catalog::cackling_counterpart(), &[perm(token)]);
        let second = tokens(&g, 0).into_iter().find(|t| *t != token).unwrap();
        assert!(!has(&g, second, Keyword::Haste), "{name}");
    }
}

/// CR 107.1b — "gets +X/+X, where X is its power" is +0/+0 for a negative power.
#[test]
fn a_negative_power_pumps_by_nothing() {
    for (def, effect) in [
        (catalog::brambleguard_captain(), catalog::brambleguard_captain().triggered_abilities.remove(0).effect),
        (catalog::hemosymbic_mite(), catalog::hemosymbic_mite().triggered_abilities.remove(0).effect),
        (catalog::wild_beastmaster(), catalog::wild_beastmaster().triggered_abilities.remove(0).effect),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let source = ready(&mut g, 0, def);
        let other = ready(&mut g, 0, bear());
        let shrink = Effect::PumpPT {
            what: Selector::This,
            power: Value::Const(-4),
            toughness: Value::ZERO,
            duration: Duration::EndOfTurn,
        };
        resolve(&mut g, &shrink, source, 0);
        g.resolve_effect(&effect, &EffectContext::for_ability(source, 0, Some(perm(other)))).unwrap();
        assert_eq!(pt(&g, other), (2, 2), "{name}");
    }
}

/// Yannik gone, no creature is exiled and the reflexive ability doesn't trigger.
#[test]
fn yannik_gone_exiles_and_distributes_nothing() {
    let mut g = pod(2);
    let yannik = ready(&mut g, 0, catalog::yannik_scavenging_sentinel());
    let other = ready(&mut g, 0, bear());
    destroy(&mut g, yannik);
    let enters = catalog::yannik_scavenging_sentinel().triggered_abilities.remove(0).effect;
    g.resolve_effect(&enters, &EffectContext::for_trigger(yannik, 0, None::<Target>, 0)).unwrap();
    assert!(on_board(&g, other));
    assert!(g.stack.is_empty());
}
