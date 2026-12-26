//! Targets an opponent chooses, and the last seated cards against their own
//! rulings (two-hundred-twenty-eighth).

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{StackItem, Target};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

/// Activate ability 0 of `id` at `targets` and leave it on the stack.
fn on_stack(g: &mut GameState, id: crabomination::card::CardId, targets: &[Target]) -> bool {
    flood(g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: targets.first().cloned(),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .is_ok()
}

fn stacked_targets(g: &GameState) -> Vec<Target> {
    match g.stack.last().unwrap() {
        StackItem::Spell { target, additional_targets, .. } | StackItem::Trigger { target, additional_targets, .. } => {
            target.iter().chain(additional_targets).cloned().collect()
        }
    }
}

/// CR 601.2c — Arena's second creature is a target chosen as the ability goes on the stack; when it is gone by
/// resolution nobody picks another (CR 608.2b), and the first is still tapped.
#[test]
fn arenas_second_fighter_is_announced() {
    let mut g = pod(2);
    let arena = ready(&mut g, 0, catalog::arena());
    let mine = ready(&mut g, 0, catalog::hill_giant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(on_stack(&mut g, arena, &[Target::Permanent(mine)]));
    assert_eq!(stacked_targets(&g), [Target::Permanent(mine), Target::Permanent(bear)]);
    g.battlefield.retain(|c| c.id != bear);
    drain_stack(&mut g);
    assert!(g.battlefield_find(mine).unwrap().tapped);
    assert!(!g.battlefield_find(giant).unwrap().tapped);
    assert_eq!(named(&g, "Hill Giant"), 2);
}

/// CR 601.2c — with no creature an opponent could name, the ability can't be activated.
#[test]
fn an_opponents_choice_needs_something_to_choose() {
    for card in [catalog::arena, catalog::magus_of_the_arena, catalog::preacher] {
        for theirs in [false, true] {
            let def = card();
            let mut g = pod(2);
            let mine = ready(&mut g, 0, catalog::hill_giant());
            if theirs {
                ready(&mut g, 1, catalog::grizzly_bears());
            }
            let targets = if def.name == "Preacher" { vec![] } else { vec![Target::Permanent(mine)] };
            let name = def.name;
            let id = ready(&mut g, 0, def);
            assert_eq!(on_stack(&mut g, id, &targets), theirs, "{name}");
        }
    }
}

/// CR 702.11b — the Witches' second target is their controller's to be stopped by hexproof, whoever picks it.
#[test]
fn cuombajj_witches_second_point_obeys_its_controllers_hexproof() {
    let mut g = pod(2);
    let witches = ready(&mut g, 0, catalog::cuombajj_witches());
    let slippery = ready(&mut g, 1, catalog::slippery_bogle());
    let mine = ready(&mut g, 0, catalog::slippery_bogle());
    script(&mut g, [DecisionAnswer::Target(Target::Permanent(slippery)), DecisionAnswer::Target(Target::Permanent(mine))]);
    assert!(on_stack(&mut g, witches, &[Target::Player(1)]));
    let picks = stacked_targets(&g);
    assert_eq!(picks.len(), 2);
    assert_ne!(picks[1], Target::Permanent(slippery));
}

/// A prompting opponent is asked before anyone gets priority, and the answer joins the ability's targets.
#[test]
fn a_person_picks_before_priority() {
    let mut g = pod(3);
    for p in &mut g.players {
        p.wants_ui = true;
    }
    let preacher = ready(&mut g, 0, catalog::preacher());
    ready(&mut g, 1, catalog::grizzly_bears());
    let far = [catalog::grizzly_bears(), catalog::hill_giant()].map(|d| ready(&mut g, 2, d));
    assert!(on_stack(&mut g, preacher, &[]));
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 0);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Player(2)))).unwrap();
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 2);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(far[1])))).unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!(stacked_targets(&g), [Target::Permanent(far[1])]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(far[1]).unwrap().controller, 0);
}

/// CR 702.21a — ward hears a target its own controller chose for the opponent's spell.
#[test]
fn ward_hears_an_opponents_choice() {
    let mut g = pod(2);
    let arena = ready(&mut g, 0, catalog::arena());
    let mine = ready(&mut g, 0, catalog::hill_giant());
    ready(&mut g, 1, catalog::waterfall_aerialist());
    assert!(on_stack(&mut g, arena, &[Target::Permanent(mine)]));
    assert_eq!(g.stack.len(), 2);
}

/// Forgotten Ancient moves any number: a share its controller gives the Ancient itself stays.
#[test]
fn forgotten_ancient_may_keep_some_counters() {
    let mut g = pod(2);
    let ancient = ready(&mut g, 0, catalog::forgotten_ancient());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(ancient).unwrap().add_counters(CounterType::PlusOnePlusOne, 5);
    g.players[0].wants_ui = true;
    upkeep(&mut g, 0);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::DamageDivision(vec![2, 3]))).unwrap();
    let on = |id| count(&g, id, CounterType::PlusOnePlusOne);
    assert_eq!((on(bear), on(ancient)), (2, 3));
}

/// CR 107.1b — "+X/+X, where X is its power" of a creature with negative power is +0/+0, not a shrink.
#[test]
fn a_negative_power_pumps_nothing() {
    for card in [catalog::chameleon_colossus, catalog::yew_spirit] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, card());
        g.battlefield_find_mut(id).unwrap().pump(-6, 0);
        let before = pt(&g, id);
        assert!(before.0 < 0);
        assert!(activate(&mut g, id, 0, &[]), "{}", card().name);
        assert_eq!(pt(&g, id), before, "{}", card().name);
    }
    for card in [catalog::berserk, catalog::xenagos_god_of_revels, catalog::storm_queen_of_wakanda] {
        assert!(format!("{:?}", card()).contains("NonNeg(PowerOf"), "{}", card().name);
    }
}

/// "Tap or untap": a bot leaves an opponent's tapped permanent alone, a person may pick either.
#[test]
fn tap_or_untap_is_a_choice() {
    use crabomination::effect::{Effect, Selector};
    let body = Effect::TapOrUntap { what: Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature) };
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    for id in [mine, theirs] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    resolve(&mut g, &body, mine, 0);
    assert_eq!((tapped(&g, mine), tapped(&g, theirs)), (false, true));
}

/// CR 603.12 — a payoff aimed as it triggers finds a spell on the stack (Silumgar Sorcerer's exploit).
#[test]
fn an_exploit_payoff_counters_a_spell() {
    let mut g = pod(2);
    let fodder = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = hand(&mut g, 1, catalog::hill_giant());
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![fodder])]);
    cast(&mut g, catalog::silumgar_sorcerer(), &[]);
    assert!(!on_board(&g, giant) && in_graveyard(&g, 1, giant));
}

/// CR 701.21a — "sacrifice it at the beginning of the next end step" is yours to do, so a creature stolen since stays.
#[test]
fn a_stolen_creature_outlives_its_reanimators_end_step() {
    for stolen in [false, true] {
        let mut g = pod(2);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::footsteps_of_the_goryo(), &[perm(bear)]);
        if stolen {
            g.battlefield_find_mut(bear).unwrap().controller = 1;
        }
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, bear), stolen);
    }
}

/// "Gains your choice of flying, deathtouch, or lifelink" is chosen as the ability resolves (CR 608.2d), not announced.
#[test]
fn a_keyword_of_your_choice_is_chosen_on_resolution() {
    use crabomination::card::Keyword;
    for (card, n, keyword) in [
        (catalog::assassin_initiate as fn() -> crabomination::card::CardDefinition, 2, Keyword::Lifelink),
        (catalog::jodahs_avenger, 0, Keyword::DoubleStrike),
        (catalog::urzas_avenger, 1, Keyword::Flying),
    ] {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        let id = ready(&mut g, 0, card());
        assert!(on_stack(&mut g, id, &[]), "{}", card().name);
        assert!(g.pending_decision.is_none(), "{}: nothing is announced", card().name);
        drain_stack(&mut g);
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Amount(n))).unwrap();
        assert!(has(&g, id, keyword), "{}", card().name);
    }
}

mod part_1 {
    use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
    use crabomination::catalog;
    use crabomination::decision::DecisionAnswer;
    use crabomination::effect::{Duration, Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
    use crabomination::game::{GameState, drain_stack};

    use super::super::cmdr_kit::*;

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
}

mod part_2 {
    use crabomination::card::{CardDefinition, CardId, CounterType};
    use crabomination::catalog;
    use crabomination::effect::{Effect, Selector, ZoneDest};
    use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
    use crabomination::game::{GameAction, GameState, drain_stack};

    use super::super::cmdr_kit::*;

    fn bear() -> CardDefinition {
        catalog::grizzly_bears()
    }

    /// `attacker` attacks seat 1; its triggers wait on the stack.
    fn declare(g: &mut GameState, attacker: CardId) {
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).unwrap();
    }

    /// Seat 1's `blocker` blocks `attacker`; the triggers wait on the stack.
    fn declare_block(g: &mut GameState, blocker: CardId, attacker: CardId) {
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).unwrap();
    }

    fn cast_waiting(g: &mut GameState, seat: usize, def: CardDefinition, target: Option<Target>) -> CardId {
        let card_id = hand(g, seat, def);
        flood(g, seat);
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        card_id
    }

    fn exile(g: &mut GameState, id: CardId, seat: usize) {
        resolve(g, &Effect::Move { what: Selector::This, to: ZoneDest::Exile }, id, seat);
    }

    /// Ogre-Head Helm's "if you do": what connected is gone, so the hand stays.
    #[test]
    fn ogre_head_helm_wheels_only_for_a_sacrifice() {
        for equipped in [false, true] {
            let mut g = pod(2);
            let helm = ready(&mut g, 0, catalog::ogre_head_helm());
            let host = ready(&mut g, 0, bear());
            let hit = if equipped { host } else { helm };
            if equipped {
                g.battlefield_find_mut(helm).unwrap().attached_to = Some(host);
            }
            let kept = hand(&mut g, 0, catalog::island());
            script(&mut g, [yes()]);
            assert!(attack(&mut g, hit, 1));
            while g.stack.is_empty() {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
            destroy(&mut g, hit);
            assert!(in_hand(&g, 0, kept), "equipped: {equipped}");
            assert_eq!(cards(&g, 0), 1);
        }
    }

    /// Dead-Iron Sledge destroys the pair that met, though it has moved on by then.
    #[test]
    fn dead_iron_sledge_remembers_who_met() {
        let mut g = pod(2);
        let sledge = ready(&mut g, 0, catalog::dead_iron_sledge());
        let attacker = ready(&mut g, 0, bear());
        let bystander = ready(&mut g, 0, bear());
        let blocker = ready(&mut g, 1, catalog::hill_giant());
        g.battlefield_find_mut(sledge).unwrap().attached_to = Some(attacker);
        assert!(attack(&mut g, attacker, 1));
        declare_block(&mut g, blocker, attacker);
        g.battlefield_find_mut(sledge).unwrap().attached_to = Some(bystander);
        drain_stack(&mut g);
        assert!(!on_board(&g, attacker) && !on_board(&g, blocker) && on_board(&g, bystander));
    }

    /// Spiny Starfish has to be there as the end step begins, and what regenerates it later is too late.
    #[test]
    fn spiny_starfish_counts_as_the_end_step_begins() {
        let regenerate = |g: &mut GameState, star: CardId| {
            assert!(activate(g, star, 0, &[]));
            destroy(g, star);
            assert!(on_board(g, star));
        };
        let mut g = pod(2);
        let star = ready(&mut g, 0, catalog::spiny_starfish());
        regenerate(&mut g, star);
        exile(&mut g, star, 0);
        until(&mut g, 0, TurnStep::End);
        assert_eq!(named(&g, "Starfish"), 0);

        let mut g = pod(2);
        let star = ready(&mut g, 0, catalog::spiny_starfish());
        end_step(&mut g, 0);
        regenerate(&mut g, star);
        until(&mut g, 1, TurnStep::End);
        assert_eq!(named(&g, "Starfish"), 0);
    }

    /// CR 603.12 — "when you mill": Saruman of Many Colors and Sigil of Myrkul do nothing over empty libraries.
    #[test]
    fn an_empty_library_mills_nothing_to_trigger_on() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::saruman_of_many_colors());
        while g.players[1].library.pop().is_some() {}
        let theirs = bury(&mut g, 1, catalog::lightning_strike());
        script(&mut g, [yes(), yes()]);
        for _ in 0..2 {
            cast(&mut g, catalog::lightning_strike(), &[Target::Player(1)]);
        }
        assert!(in_graveyard(&g, 1, theirs));
        assert_eq!(life(&g, 1), 14);

        let mut g = pod(2);
        ready(&mut g, 0, catalog::sigil_of_myrkul());
        let grown = ready(&mut g, 0, bear());
        while g.players[0].library.pop().is_some() {}
        for _ in 0..4 {
            bury(&mut g, 0, bear());
        }
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!(pt(&g, grown), (2, 2));
    }

    /// Celestial Gatekeeper may target itself, but is exiled before anything returns.
    #[test]
    fn celestial_gatekeeper_never_returns_itself() {
        let mut g = pod(2);
        let warden = ready(&mut g, 0, catalog::soul_warden());
        let keeper = ready(&mut g, 0, catalog::celestial_gatekeeper());
        let before = life(&g, 0);
        destroy(&mut g, keeper);
        assert!(on_board(&g, warden) && exiled(&g, keeper));
        assert_eq!(life(&g, 0), before);
    }

    /// Void Stalker, stolen, is shuffled into its owner's library.
    #[test]
    fn a_stolen_void_stalker_shuffles_its_owners_library() {
        assert!((0..8).any(|seed| {
            let mut g = pod(2);
            g.rng.reseed(seed);
            let stalker = ready(&mut g, 1, catalog::void_stalker());
            g.battlefield_find_mut(stalker).unwrap().controller = 0;
            let mine = ready(&mut g, 0, bear());
            assert!(activate(&mut g, stalker, 0, &[perm(mine)]));
            let library = &g.players[1].library;
            assert!(library.iter().any(|c| c.id == stalker));
            library.iter().next().unwrap().id != stalker
        }));
    }

    /// Sphinx-Bone Wand gone before its trigger resolves takes no counter and deals no damage.
    #[test]
    fn sphinx_bone_wand_gone_deals_nothing() {
        let mut g = pod(2);
        let wand = ready(&mut g, 0, catalog::sphinx_bone_wand());
        g.battlefield_find_mut(wand).unwrap().counters.insert(CounterType::Charge, 2);
        script(&mut g, [yes()]);
        cast_waiting(&mut g, 0, catalog::lightning_strike(), Some(Target::Player(1)));
        destroy(&mut g, wand);
        assert_eq!((life(&g, 0), life(&g, 1)), (20, 17));
    }

    /// Damping Engine lets only the player it holds back sacrifice to it.
    #[test]
    fn damping_engine_is_no_sacrifice_outlet() {
        let mut g = pod(3);
        let engine = ready(&mut g, 1, catalog::damping_engine());
        let mine = ready(&mut g, 0, bear());
        assert!(!activate(&mut g, engine, 0, &[]));
        assert!(on_board(&g, mine));
        ready(&mut g, 0, bear());
        assert!(activate(&mut g, engine, 0, &[]));
    }

    /// Dragonlord Kolaghan looks at the graveyard as the spell is cast, and not again.
    #[test]
    fn dragonlord_kolaghan_reads_the_graveyard_as_it_triggers() {
        for (there, after) in [(true, 10), (false, 20)] {
            let mut g = pod(3);
            ready(&mut g, 0, catalog::dragonlord_kolaghan());
            if there {
                let namesake = bury(&mut g, 1, bear());
                cast_waiting(&mut g, 1, bear(), None);
                exile(&mut g, namesake, 1);
            } else {
                cast_waiting(&mut g, 1, bear(), None);
                bury(&mut g, 1, bear());
                drain_stack(&mut g);
            }
            assert_eq!(life(&g, 1), after, "in the graveyard as cast: {there}");
        }
    }

    /// Porphyry Nodes: tied with an indestructible creature, the other one is destroyed.
    #[test]
    fn porphyry_nodes_passes_over_an_indestructible_tie() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::porphyry_nodes());
        let thopter = ready(&mut g, 0, catalog::ornithopter());
        let myr = ready(&mut g, 1, catalog::darksteel_myr());
        upkeep(&mut g, 0);
        assert!(!on_board(&g, thopter) && on_board(&g, myr));
    }

    /// Chandra, Pyromaster's ultimate copies only a card this activation exiled.
    #[test]
    fn chandra_pyromaster_forgets_an_earlier_ultimate() {
        let mut g = pod(2);
        let chandra = ready(&mut g, 0, catalog::chandra_pyromaster());
        g.battlefield_find_mut(chandra).unwrap().counters.insert(CounterType::Loyalty, 8);
        let old = g.add_card_to_exile(0, catalog::lightning_bolt());
        g.exile.iter_mut().find(|c| c.id == old).unwrap().exiled_with = Some(chandra);
        script(&mut g, [yes(), yes(), yes()]);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: chandra, ability_index: 2, target: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        assert_eq!(life(&g, 1), 20);
    }

    /// Impetuous Protege's X is 0 when the greatest power is negative (CR 107.1b).
    #[test]
    fn impetuous_protege_never_shrinks() {
        let mut g = pod(2);
        let theirs = ready(&mut g, 1, bear());
        cast(&mut g, catalog::disorient(), &[perm(theirs)]);
        g.battlefield_find_mut(theirs).unwrap().tapped = true;
        let protege = ready(&mut g, 0, catalog::impetuous_protege());
        assert!(attack(&mut g, protege, 1));
        assert_eq!(pt(&g, protege), (0, 4));
    }

    /// Ib Halfheart: a Goblin that left before the trigger resolved wasn't sacrificed, so it deals nothing.
    #[test]
    fn ib_halfheart_needs_the_goblin_to_sacrifice() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::ib_halfheart_goblin_tactician());
        let goblin = ready(&mut g, 0, catalog::goblin_piker());
        let blocker = ready(&mut g, 1, catalog::hill_giant());
        assert!(attack(&mut g, goblin, 1));
        declare_block(&mut g, blocker, goblin);
        destroy(&mut g, goblin);
        assert!(on_board(&g, blocker));
    }

    /// Eumidian Wastewaker: a defending player with no hand has to sacrifice.
    #[test]
    fn eumidian_wastewaker_takes_a_permanent_from_an_empty_hand() {
        let mut g = pod(2);
        let waker = ready(&mut g, 0, catalog::eumidian_wastewaker());
        hand(&mut g, 0, bear());
        let land = ready(&mut g, 1, catalog::island());
        assert!(attack(&mut g, waker, 1));
        assert!(in_graveyard(&g, 1, land));
    }

    /// Brood of Cockroaches watches for *your* graveyard: a stolen one goes to its owner's.
    #[test]
    fn a_stolen_brood_of_cockroaches_costs_nothing() {
        let mut g = pod(2);
        let brood = ready(&mut g, 1, catalog::brood_of_cockroaches());
        g.battlefield_find_mut(brood).unwrap().controller = 0;
        destroy(&mut g, brood);
        until(&mut g, 0, TurnStep::End);
        assert!(in_graveyard(&g, 1, brood));
        assert_eq!(life(&g, 0), 20);
    }

    /// CR 603.4 — the Young Hero Role's "if its toughness is 3 or less" is asked again on resolution.
    #[test]
    fn young_hero_asks_its_toughness_twice() {
        let mut g = pod(2);
        let veteran = ready(&mut g, 0, catalog::embereth_veteran());
        let hero = ready(&mut g, 0, bear());
        assert!(activate(&mut g, veteran, 0, &[perm(hero)]));
        declare(&mut g, hero);
        g.battlefield_find_mut(hero).unwrap().counters.insert(CounterType::PlusOnePlusOne, 2);
        drain_stack(&mut g);
        assert_eq!(count(&g, hero, CounterType::PlusOnePlusOne), 2);
    }
}

mod part_3 {
    use super::super::cmdr_kit::*;
    use crabomination::card::CounterType;
    use crabomination::catalog;
    use crabomination::decision::DecisionAnswer;
    use crabomination::game::types::{GameAction, TurnStep};
    use crabomination::game::{EffectContext, GameEvent, drain_stack};

    /// CR 603.4 — "if this card is in your graveyard" is asked again as the trigger resolves.
    #[test]
    fn graveyard_triggers_need_their_card_still_there() {
        for gone in [false, true] {
            let mut g = pod(2);
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            assert!(attack(&mut g, bear, 1));
            for def in [catalog::vengeful_pharaoh(), catalog::bridge_from_below()] {
                let effect = def.triggered_abilities[0].effect.clone();
                let id = if gone { hand(&mut g, 1, def) } else { bury(&mut g, 1, def) };
                g.resolve_effect(&effect, &EffectContext::for_ability(id, 1, Some(perm(bear)))).unwrap();
            }
            assert_eq!(on_board(&g, bear), gone);
            assert_eq!(tokens(&g, 1).len(), usize::from(!gone));
        }
    }

    /// Evolving Adaptive compares again on resolution: two 2/2s at once are one counter.
    #[test]
    fn evolving_adaptive_compares_on_resolution() {
        let mut g = pod(2);
        let adaptive = enters(&mut g, 0, catalog::evolving_adaptive());
        let entered = [(); 2].map(|_| GameEvent::PermanentEntered { card_id: ready(&mut g, 0, catalog::grizzly_bears()) });
        g.dispatch_triggers_for_events(&entered);
        drain_stack(&mut g);
        assert_eq!(count(&g, adaptive, CounterType::Oil), 2);
    }

    /// Evolving Door offers the card it just found, not one an earlier activation left in exile.
    #[test]
    fn evolving_door_casts_this_find() {
        let mut g = pod(2);
        let door = ready(&mut g, 0, catalog::evolving_door());
        ready(&mut g, 0, catalog::grizzly_bears());
        let old = g.add_card_to_exile(0, catalog::hill_giant());
        g.exile.iter_mut().find(|c| c.id == old).unwrap().exiled_with = Some(door);
        let found = g.add_card_to_library(0, catalog::creeping_trailblazer());
        assert!(activate(&mut g, door, 0, &[]));
        assert!(on_board(&g, found) && exiled(&g, old));
    }

    /// CR 603.3a — "whenever fortified land …" is the Fortification's: its controller's trigger, whoever has the land.
    #[test]
    fn a_fortification_owns_its_trigger() {
        for def in [catalog::darksteel_garrison(), catalog::c_a_m_p()] {
            let mut g = pod(2);
            let fort = ready(&mut g, 0, def);
            let forest = ready(&mut g, 1, catalog::forest());
            g.battlefield_find_mut(fort).unwrap().attached_to = Some(forest);
            let [mine, theirs] = [0, 1].map(|seat| ready(&mut g, seat, catalog::grizzly_bears()));
            g.priority.player_with_priority = 1;
            let tap =
                GameAction::ActivateAbility { card_id: forest, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
            g.perform_action(tap).unwrap();
            drain_stack(&mut g);
            assert_eq!((pt(&g, mine), pt(&g, theirs)), ((3, 3), (2, 2)));
        }
    }

    /// Leonin Bola's ability is the equipped creature's: its controller activates it.
    #[test]
    fn leonin_bola_arms_the_hosts_controller() {
        let mut g = pod(2);
        let bola = ready(&mut g, 0, catalog::leonin_bola());
        let host = ready(&mut g, 1, catalog::grizzly_bears());
        let victim = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(bola).unwrap().attached_to = Some(host);
        g.priority.player_with_priority = 1;
        let throw = GameAction::ActivateAbility {
            card_id: host,
            ability_index: 0,
            target: Some(perm(victim)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        g.perform_action(throw).unwrap();
        drain_stack(&mut g);
        assert!(tapped(&g, host) && tapped(&g, victim));
        assert_eq!(g.battlefield_find(bola).unwrap().attached_to, None);
    }

    /// CR 700.4 — a creature exiled as it is destroyed didn't die: Kalitas makes no Vampire.
    #[test]
    fn kalitas_needs_the_creature_to_die() {
        for (peace, vampires) in [(false, 1), (true, 0)] {
            let mut g = pod(2);
            let kalitas = ready(&mut g, 0, catalog::kalitas_bloodchief_of_ghet());
            let victim = ready(&mut g, 1, catalog::serra_angel());
            if peace {
                ready(&mut g, 1, catalog::rest_in_peace());
            }
            assert!(activate(&mut g, kalitas, 0, &[perm(victim)]));
            assert!(!on_board(&g, victim));
            assert_eq!(tokens(&g, 0).len(), vampires);
        }
    }

    /// CR 603.4 — Vanille asks for {3}{B}{G} only with Fang beside it.
    #[test]
    fn vanille_asks_nothing_without_fang() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::vanille_cheerful_lcie());
        flood(&mut g, 0);
        let full = g.players[0].mana_pool.total();
        script(&mut g, [yes()]);
        begin(&mut g, 0, TurnStep::PreCombatMain);
        assert_eq!(g.players[0].mana_pool.total(), full);
    }

    /// Jodah puts "the rest" on the bottom: the legend it found, left uncast, stays in exile.
    #[test]
    fn jodah_leaves_a_declined_legend_in_exile() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::jodah_the_unifier());
        let lotho = on_top(&mut g, 0, catalog::lotho_corrupt_shirriff());
        let passed = on_top(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Bool(false)]);
        cast(&mut g, catalog::zur_the_enchanter(), &[]);
        assert!(exiled(&g, lotho));
        assert_eq!(g.players[0].library.last().map(|c| c.id), Some(passed));
    }
}

mod part_4 {
    use crabomination::card::{CounterType, Keyword, Value};
    use crabomination::catalog;
    use crabomination::decision::DecisionAnswer;
    use crabomination::effect::{Duration, Effect, Selector};
    use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};

    use super::super::cmdr_kit::*;

    /// CR 508.4 — Najeela's Warrior attacks whomever its controller chooses, not only the player
    /// the triggering Warrior attacks.
    #[test]
    fn najeelas_warrior_picks_its_own_defender() {
        let mut g = pod(3);
        let najeela = ready(&mut g, 0, catalog::najeela_the_blade_blossom());
        script(&mut g, [DecisionAnswer::Target(Target::Player(2))]);
        assert!(attack(&mut g, najeela, 1));
        let warrior = tokens(&g, 0)[0];
        let aim = g.attacking().iter().find(|a| a.attacker == warrior).unwrap().target;
        assert_eq!(aim, AttackTarget::Player(2));
    }

    /// Maralen counts every Elf and Faerie you control, a kindred enchantment (Bitterblossom) included.
    #[test]
    fn maralen_counts_a_faerie_enchantment() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::bitterblossom());
        let bears = on_top(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, catalog::maralen_fae_ascendant(), &[]);
        assert!(exiled(&g, bears));
        g.priority.player_with_priority = 0;
        let free = GameAction::CastFromZoneWithoutPaying {
            card_id: bears,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(g.perform_action(free).is_ok());
    }

    /// Stream of Consciousness with no card targeted still has the target player shuffle.
    #[test]
    fn stream_of_consciousness_shuffles_with_no_cards() {
        let mut g = pod(2);
        let order = |g: &crabomination::game::GameState| g.players[1].library.iter().map(|c| c.id).collect::<Vec<_>>();
        let before = order(&g);
        cast(&mut g, catalog::stream_of_consciousness(), &[Target::Player(1)]);
        assert_ne!(order(&g), before);
    }

    /// CR 603.12 — Hans Eriksson's fight is a reflexive trigger: it waits on the stack after the
    /// creature has entered.
    #[test]
    fn hans_erikssons_fight_can_be_responded_to() {
        let mut g = pod(2);
        let bears = on_top(&mut g, 0, catalog::grizzly_bears());
        let hans = ready(&mut g, 0, catalog::hans_eriksson());
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: hans, target: AttackTarget::Player(1) }]))
            .unwrap();
        for _ in 0..2 {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(on_board(&g, bears));
        assert_eq!((g.stack.len(), g.battlefield_find(hans).unwrap().damage), (1, 0));
        crabomination::game::drain_stack(&mut g);
        assert_eq!(g.battlefield_find(hans).unwrap().damage, 2);
    }

    /// Atraxa's Skitterfang's ruling — the keyword is chosen as the reflexive trigger resolves.
    #[test]
    fn atraxas_skitterfang_chooses_on_resolution() {
        let mut g = pod(2);
        let fang = ready(&mut g, 0, catalog::atraxas_skitterfang());
        g.battlefield_find_mut(fang).unwrap().add_counters(CounterType::Oil, 1);
        script(&mut g, [yes(), DecisionAnswer::Amount(2)]);
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert!(has(&g, fang, Keyword::Deathtouch));
    }

    /// Fortune's Favor targets the opponent who separates the cards.
    #[test]
    fn fortunes_favor_targets_an_opponent() {
        let g = pod(3);
        assert!(catalog::fortunes_favor().effect.requires_target());
        assert!(legal(&g, catalog::fortunes_favor(), &[Target::Player(2)]));
        assert!(!legal(&g, catalog::fortunes_favor(), &[Target::Player(0)]));
    }

    /// Anoint with Affliction's ruling — any creature is a legal target; what is exiled is asked as it
    /// resolves.
    #[test]
    fn anoint_with_affliction_asks_on_resolution() {
        for poison in [0, 3] {
            let mut g = pod(2);
            let wurm = ready(&mut g, 1, catalog::craw_wurm());
            g.players[1].poison_counters = poison;
            cast(&mut g, catalog::anoint_with_affliction(), &[perm(wurm)]);
            assert_eq!(exiled(&g, wurm), poison == 3);
        }
    }

    /// Arni Brokenbrow's boast sets his base power (CR 613.4b): counters on him don't make it a loss.
    #[test]
    fn arni_brokenbrow_compares_with_his_base_power() {
        let mut g = pod(2);
        let arni = ready(&mut g, 0, catalog::arni_brokenbrow());
        ready(&mut g, 0, catalog::serra_angel());
        let c = g.battlefield_find_mut(arni).unwrap();
        c.add_counters(CounterType::PlusOnePlusOne, 3);
        c.attacked_this_turn = true;
        assert!(activate(&mut g, arni, 0, &[]));
        assert_eq!(pt(&g, arni), (8, 6));
    }

    /// Horrid Shadowspinner's ruling — the discard is its power as you chose to draw, though the cards
    /// drawn have grown it since (Empyrial Armor).
    #[test]
    fn horrid_shadowspinner_discards_the_power_it_drew() {
        let mut g = pod(2);
        let spinner = ready(&mut g, 0, catalog::horrid_shadowspinner());
        let armor = ready(&mut g, 0, catalog::empyrial_armor());
        g.battlefield_find_mut(armor).unwrap().attached_to = Some(spinner);
        hand(&mut g, 0, catalog::forest());
        assert_eq!(pt(&g, spinner).0, 3);
        script(&mut g, [yes()]);
        assert!(attack(&mut g, spinner, 1));
        assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (1, 3));
    }

    /// Venom destroys each non-Wall creature blocking its host, not the Wall beside it, and still does
    /// once the Aura has moved on.
    #[test]
    fn venom_spares_the_wall_in_a_double_block() {
        let mut g = pod(2);
        let giant = ready(&mut g, 0, catalog::hill_giant());
        let other = ready(&mut g, 0, catalog::hill_giant());
        let venom = ready(&mut g, 0, catalog::venom());
        g.battlefield_find_mut(venom).unwrap().attached_to = Some(giant);
        let wall = ready(&mut g, 1, catalog::wall_of_stone());
        let angel = ready(&mut g, 1, catalog::serra_angel());
        assert!(attack(&mut g, giant, 1));
        assert!(block(&mut g, &[(wall, giant), (angel, giant)]));
        g.battlefield_find_mut(venom).unwrap().attached_to = Some(other);
        combat(&mut g);
        assert!(on_board(&g, wall) && !on_board(&g, angel));
    }

    /// CR 107.1b — Arahbo's X is 0 for a Cat with negative power, not a loss.
    #[test]
    fn arahbos_bonus_is_never_negative() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::arahbo_roar_of_the_world());
        let lions = ready(&mut g, 0, catalog::savannah_lions());
        let shrink = Effect::PumpPT {
            what: Selector::This,
            power: Value::Const(-3),
            toughness: Value::ZERO,
            duration: Duration::EndOfTurn,
        };
        resolve(&mut g, &shrink, lions, 0);
        let before = pt(&g, lions);
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        assert!(attack(&mut g, lions, 1));
        assert!(has(&g, lions, Keyword::Trample));
        assert_eq!(pt(&g, lions), before);
    }

    /// Galloping Lizrog's ruling — the +1/+1 counters it has itself may be removed and doubled too.
    #[test]
    fn galloping_lizrog_doubles_its_own_counters() {
        let mut g = pod(2);
        let lizrog = ready(&mut g, 0, catalog::galloping_lizrog());
        let bears = ready(&mut g, 0, catalog::grizzly_bears());
        for id in [lizrog, bears] {
            g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        }
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([9; 2].map(crabomination::decision::DecisionAnswer::Amount)));
        resolve(&mut g, &Effect::DoubleP1P1CountersFromYourCreatures, lizrog, 0);
        assert_eq!((count(&g, lizrog, CounterType::PlusOnePlusOne), count(&g, bears, CounterType::PlusOnePlusOne)), (4, 0));
    }

    /// CR 406.3 — Ignorant Bliss exiles the hand face down.
    #[test]
    fn ignorant_bliss_hides_the_hand() {
        let mut g = pod(2);
        let bears = hand(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::ignorant_bliss(), &[]);
        assert!(g.exile.iter().find(|c| c.id == bears).unwrap().face_down);
        end_step(&mut g, 0);
        assert!(in_hand(&g, 0, bears));
        assert!(!g.players[0].hand.iter().any(|c| c.face_down));
    }
}
