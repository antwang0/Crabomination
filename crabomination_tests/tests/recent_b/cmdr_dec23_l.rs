//! The two-hundred-eleventh Commander run's corrected cards.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

/// Seat 0 is a person at a table of `n`.
fn person(n: usize) -> GameState {
    let mut g = pod(n);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    g
}

fn pass_until_asked(g: &mut GameState) {
    for _ in 0..20 {
        if g.pending_decision.is_some() {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("nothing asked");
}

fn answer_targets(g: &mut GameState, seat: usize) {
    while let Some(Decision::ChooseTarget { .. }) = g.pending_decision.as_ref().map(|d| &d.decision) {
        g.submit_decision(DecisionAnswer::Target(Target::Player(seat))).unwrap();
        if g.pending_decision.is_none() {
            pass_until_asked(g);
        }
    }
}

/// CR 608.2d — "you may choose a nonland card from it": a person may take none of them, or one.
#[test]
fn cr_608_2d_a_person_may_leave_the_revealed_hand_alone() {
    for def in [
        catalog::vendilion_clique as fn() -> CardDefinition,
        catalog::severance_priest,
        catalog::oildeep_gearhulk,
        catalog::invasion_of_gobakhan,
    ] {
        for takes in [false, true] {
            let mut g = person(3);
            let bear = hand(&mut g, 1, catalog::grizzly_bears());
            let id = hand(&mut g, 0, def());
            flood(&mut g, 0);
            g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
                .unwrap();
            pass_until_asked(&mut g);
            answer_targets(&mut g, 1);
            // The Siege's protector.
            while let Some(Decision::ChooseOption { .. }) = g.pending_decision.as_ref().map(|d| &d.decision) {
                g.submit_decision(DecisionAnswer::Amount(0)).unwrap();
                if g.pending_decision.is_none() {
                    pass_until_asked(&mut g);
                }
                answer_targets(&mut g, 1);
            }
            let Decision::ChooseCards { min: 0, max: 1, candidates, .. } = &g.pending_decision.as_ref().unwrap().decision else {
                panic!("{}: {:?}", def().name, g.pending_decision);
            };
            assert_eq!(candidates.len(), 1);
            g.submit_decision(DecisionAnswer::Cards(if takes { vec![bear] } else { vec![] })).unwrap();
            assert_eq!(in_hand(&g, 1, bear), !takes, "{} takes: {takes}", def().name);
        }
    }
}

/// "Discard any number of cards": a person may discard fewer than all of them.
#[test]
fn a_person_discards_any_number() {
    let mut g = person(2);
    let ids: Vec<CardId> = (0..3).map(|_| hand(&mut g, 0, catalog::grizzly_bears())).collect();
    let any = Effect::DiscardAnyNumber { who: Selector::You, filter: crabomination::card::SelectionRequirement::Any, max: None };
    let mut def = catalog::divination();
    def.effect = any;
    let spell = hand(&mut g, 0, def);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    pass_until_asked(&mut g);
    let Decision::ChooseCards { min: 0, max: 3, .. } = &g.pending_decision.as_ref().unwrap().decision else {
        panic!("{:?}", g.pending_decision);
    };
    g.submit_decision(DecisionAnswer::Cards(vec![ids[1]])).unwrap();
    assert_eq!(ids.iter().map(|&id| in_hand(&g, 0, id)).collect::<Vec<_>>(), [true, false, true]);
}

/// CR 611.2 — "if this enchantment leaves the battlefield, this effect continues until end of turn".
#[test]
fn titanias_song_goes_on_until_end_of_turn() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let song = ready(&mut g, 1, catalog::titanias_song());
    destroy(&mut g, song);
    let late = ready(&mut g, 1, catalog::jalum_tome());
    for (id, mv) in [(ring, 1), (late, 3)] {
        let cp = g.computed_permanent(id).unwrap();
        assert_eq!((cp.power, cp.toughness, cp.lost_all_abilities), (mv, mv, true));
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    let cp = g.computed_permanent(ring).unwrap();
    assert!(!cp.card_types().contains(&CardType::Creature) && !cp.lost_all_abilities);
}

/// CR 609.4b — one spell a use, and not one the mana paid for as it was.
#[test]
fn north_star_is_for_one_spell() {
    let bolt = |g: &mut GameState, pay: Color| {
        let id = hand(g, 0, catalog::lightning_bolt());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(pay, 1);
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastSpell {
                card_id: id,
                target: Some(Target::Player(1)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::north_star());
    assert!(activate(&mut g, star, 0, &[]));
    assert!(bolt(&mut g, Color::Red), "its own color uses nothing up");
    assert!(bolt(&mut g, Color::Green));
    assert!(!bolt(&mut g, Color::Green), "one spell");
}

/// CR 614.9 / 509.1h — "all damage … by unblocked creatures", noncombat too; a blocked or idle one's is not.
#[test]
fn veteran_bodyguard_takes_an_unblocked_creatures_ping() {
    for (attacks, blocked) in [(true, false), (true, true), (false, false)] {
        let mut g = pod(2);
        g.active_player_idx = 1;
        let guard = ready(&mut g, 0, catalog::veteran_bodyguard());
        let wall = ready(&mut g, 0, catalog::grizzly_bears());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        if attacks {
            assert!(attack(&mut g, bear, 0));
            g.step = TurnStep::DeclareBlockers;
            if blocked {
                assert!(block(&mut g, &[(wall, bear)]));
            }
        }
        let ping = Effect::DealDamage { to: Selector::Player(crabomination::effect::PlayerRef::Seat(0)), amount: Value::ONE };
        resolve(&mut g, &ping, bear, 1);
        let taken = (20 - life(&g, 0), g.battlefield_find(guard).unwrap().damage);
        assert_eq!(taken, if attacks && !blocked { (0, 1) } else { (1, 0) }, "attacks {attacks} blocked {blocked}");
    }
}

/// CR 702.34a — "Flashback—{3}{R}, remove X loyalty counters from among planeswalkers you control … X can't be 0".
#[test]
fn light_up_the_night_flashes_back_for_loyalty() {
    let mut g = pod(2);
    let spell = bury(&mut g, 0, catalog::light_up_the_night());
    let cast = |g: &mut GameState, x| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastFlashback {
                card_id: spell,
                target: Some(Target::Player(1)),
                additional_targets: vec![],
                mode: None,
                x_value: x,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!cast(&mut g, Some(1)), "no planeswalker");
    let walkers = [ready(&mut g, 0, catalog::jace_beleren()), ready(&mut g, 0, catalog::karn_liberated())];
    let loyalty = |g: &GameState| walkers.iter().map(|&id| count(g, id, CounterType::Loyalty)).sum::<u32>();
    let start = loyalty(&g);
    assert!(start >= 4);
    assert!(!cast(&mut g, Some(0)) && !cast(&mut g, Some(start + 1)));
    let mut bot = g.clone();
    assert!(cast(&mut g, Some(3)));
    assert_eq!((life(&g, 1), loyalty(&g)), (17, start - 3));
    assert!(exiled(&g, spell));
    assert!(cast(&mut bot, None), "a seat nobody asks spends what leaves each its last");
    assert_eq!((life(&bot, 1), loyalty(&bot)), (20 - (start as i32 - 2), 2));
}

/// "Choose a creature you control or a warped creature card you own in exile": without either it can't be cast.
#[test]
fn close_encounter_reads_a_warped_card() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::hill_giant());
    assert!(!legal(&g, catalog::close_encounter(), &[perm(foe)]), "nothing to choose");
    g.add_card_to_exile(0, catalog::hill_giant());
    assert!(!legal(&g, catalog::close_encounter(), &[perm(foe)]), "an exiled card that never warped");
    let warper = hand(&mut g, 0, catalog::starfield_shepherd());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: warper,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(exiled(&g, warper));
    cast(&mut g, catalog::close_encounter(), &[perm(foe)]);
    assert!(!on_board(&g, foe), "3 damage from the warped 3/2");
}

/// CR 608.2d — a pick from a hand is one of the cards offered, and all that are owed.
#[test]
fn cr_608_2d_a_pick_is_one_of_the_cards_offered() {
    let mut g = person(2);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    let island = hand(&mut g, 1, catalog::island());
    let duress = hand(&mut g, 0, catalog::thoughtseize());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: duress,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    pass_until_asked(&mut g);
    for wrong in [vec![], vec![island], vec![bear, island], vec![bear, bear]] {
        assert!(g.submit_decision(DecisionAnswer::Discard(wrong)).is_err() && g.pending_decision.is_some());
    }
    g.submit_decision(DecisionAnswer::Discard(vec![bear])).unwrap();
    assert!(in_graveyard(&g, 1, bear) && in_hand(&g, 1, island));
}

// ── Clauses the cards' own comments said were dropped ───────────────────────

/// CR 707.2 — the creature Cytoshape copies is chosen, not targeted: an opponent's hexproof one will do.
#[test]
fn cytoshape_copies_what_it_does_not_target() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let slippery = ready(&mut g, 1, catalog::gladecover_scout());
    ready(&mut g, 1, catalog::isamaru_hound_of_konda());
    let spell = hand(&mut g, 0, catalog::cytoshape());
    script(&mut g, [DecisionAnswer::Cards(vec![slippery])]);
    assert!(cast_x(&mut g, spell, &[perm(mine)], None, None));
    assert_eq!(g.battlefield_find(mine).unwrap().definition.name, "Gladecover Scout");
}

/// CR 702.14c — a creature with Street Savvy blocks past landwalk; one without doesn't.
#[test]
fn street_savvy_blocks_landwalkers() {
    for savvy in [false, true] {
        let mut g = pod(2);
        let walker = ready(&mut g, 0, catalog::cat_warriors());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        ready(&mut g, 1, catalog::forest());
        if savvy {
            let aura = ready(&mut g, 1, catalog::street_savvy());
            g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
        }
        assert!(attack(&mut g, walker, 1));
        assert_eq!(block(&mut g, &[(bear, walker)]), savvy);
    }
}

/// Addle: "a card of that color", not any card.
#[test]
fn addle_takes_a_card_of_the_chosen_color() {
    for (color, taken) in [(Color::Green, true), (Color::Blue, false)] {
        let mut g = pod(2);
        let island = hand(&mut g, 1, catalog::island());
        let bear = hand(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Color(color)]);
        cast(&mut g, catalog::addle(), &[Target::Player(1)]);
        assert_eq!((in_graveyard(&g, 1, bear), in_hand(&g, 1, island)), (taken, true));
    }
}

/// Guidelight Pathmaker puts a cheap artifact onto the battlefield, a dear one into the hand.
#[test]
fn guidelight_pathmaker_deploys_a_cheap_artifact() {
    for (def, deployed) in [(catalog::sol_ring as fn() -> CardDefinition, true), (catalog::jalum_tome, false)] {
        let mut g = pod(2);
        let found = g.add_card_to_library(0, def());
        script(&mut g, [DecisionAnswer::Search(Some(found))]);
        enters(&mut g, 0, catalog::guidelight_pathmaker());
        assert_eq!((on_board(&g, found), in_hand(&g, 0, found)), (deployed, !deployed));
    }
}

/// CR 602.5b — "with threshold … has {R}: +1/+0": without it there is no such ability.
#[test]
fn fledgling_dragon_breathes_at_threshold() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::fledgling_dragon());
    flood(&mut g, 0);
    assert!(!activate(&mut g, dragon, 0, &[]));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::island());
    }
    assert!(activate(&mut g, dragon, 0, &[]));
    assert_eq!(pt(&g, dragon), (6, 5));
}

/// CR 700.9 / 601.2h — the sacrifice is a cost, and a modified creature draws the card.
#[test]
fn lethal_throwdown_draws_for_a_modified_sacrifice() {
    for modified in [false, true] {
        let mut g = pod(2);
        let foe = ready(&mut g, 1, catalog::hill_giant());
        assert!(!legal(&g, catalog::lethal_throwdown(), &[perm(foe)]), "nothing to sacrifice");
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if modified {
            g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        }
        let before = cards(&g, 0);
        cast(&mut g, catalog::lethal_throwdown(), &[perm(foe)]);
        assert!(!on_board(&g, foe) && !on_board(&g, bear));
        assert_eq!(cards(&g, 0) - before, usize::from(modified));
    }
}

/// CR 603.2 — "this creature deals damage, its controller gains that much life" is a trigger; lifelink it isn't.
#[test]
fn genju_of_the_fields_gains_by_a_trigger() {
    let mut g = pod(2);
    let plains = ready(&mut g, 0, catalog::plains());
    let genju = ready(&mut g, 0, catalog::genju_of_the_fields());
    g.battlefield_find_mut(genju).unwrap().attached_to = Some(plains);
    flood(&mut g, 0);
    assert!(activate(&mut g, genju, 0, &[]));
    assert!(pt(&g, plains) == (2, 5) && !has(&g, plains, Keyword::Lifelink));
    assert!(attack(&mut g, plains, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

/// Imprison: {1} counters its host's {T} ability, or takes the host out of combat; unpaid, the Aura goes.
#[test]
fn imprison_stops_its_host_for_a_mana() {
    for pays in [false, true] {
        let mut g = pod(2);
        let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
        let aura = ready(&mut g, 0, catalog::imprison());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(pinger);
        g.players[0].mana_pool.add_colorless(1);
        script(&mut g, [DecisionAnswer::Bool(pays)]);
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::ActivateAbility {
            card_id: pinger,
            ability_index: 0,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!((life(&g, 0), on_board(&g, aura)), if pays { (20, true) } else { (19, false) });
    }
    // CR 509.1h — a blocker taken out of combat this way leaves its attacker unblocked.
    let mut g = pod(2);
    let attacker = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::hill_giant());
    let aura = ready(&mut g, 0, catalog::imprison());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(wall);
    g.players[0].mana_pool.add_colorless(1);
    assert!(attack(&mut g, attacker, 1));
    g.players[0].mana_pool.add_colorless(1);
    script(&mut g, [yes()]);
    assert!(block(&mut g, &[(wall, attacker)]));
    combat(&mut g);
    assert_eq!((life(&g, 1), tapped(&g, wall), on_board(&g, attacker)), (18, true, true));
}

/// CR 615.12 — Lava Burst's damage to a creature can't be prevented; to a player it can.
#[test]
fn lava_burst_burns_through_prevention() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    let shield = Effect::PreventNextDamage { target: Selector::Target(0), amount: Value::Const(5) };
    let ctx = crabomination::game::effects::EffectContext::for_ability(bear, 1, Some(perm(bear)));
    g.resolve_effect(&shield, &ctx).unwrap();
    let burst = hand(&mut g, 0, catalog::lava_burst());
    assert!(cast_x(&mut g, burst, &[perm(bear)], Some(2), None));
    assert!(!on_board(&g, bear));
}

/// CR 615.7 — Reverse Damage names its source: another's damage goes through.
#[test]
fn reverse_damage_is_for_one_source() {
    let mut g = pod(2);
    let [a, b] = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::grizzly_bears())];
    script(&mut g, [DecisionAnswer::Target(perm(a))]);
    cast(&mut g, catalog::reverse_damage(), &[]);
    for (from, now) in [(b, 18), (a, 21), (a, 18)] {
        let hit = Effect::DealDamage {
            to: Selector::Player(crabomination::effect::PlayerRef::Seat(0)),
            amount: Value::Const(g.battlefield_find(from).unwrap().power()),
        };
        resolve(&mut g, &hit, from, 1);
        assert_eq!(life(&g, 0), now);
    }
}

/// Cry of the Carnarium exiles what died earlier this turn, and nothing older.
#[test]
fn cry_of_the_carnarium_exiles_the_turns_dead() {
    let mut g = pod(2);
    let old = bury(&mut g, 1, catalog::grizzly_bears());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    let here = ready(&mut g, 1, catalog::llanowar_elves());
    cast(&mut g, catalog::cry_of_the_carnarium(), &[]);
    assert_eq!((exiled(&g, bear), exiled(&g, here), in_graveyard(&g, 1, old)), (true, true, true));
}

/// "Each **other** creature that player controls": the first target takes 4 and no more.
#[test]
fn flames_of_the_raze_boar_spares_its_target_the_second_wave() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::serra_angel());
    let mut ox = catalog::hill_giant();
    ox.toughness = 7;
    let [big, small] = [ready(&mut g, 1, ox), ready(&mut g, 1, catalog::hill_giant())];
    cast(&mut g, catalog::flames_of_the_raze_boar(), &[perm(big)]);
    assert_eq!([big, small].map(|id| g.battlefield_find(id).unwrap().damage), [4, 2]);
}

/// Silence the Believers takes the Auras along.
#[test]
fn silence_the_believers_exiles_the_auras() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = ready(&mut g, 1, catalog::holy_strength());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    cast(&mut g, catalog::silence_the_believers(), &[perm(bear)]);
    assert!(exiled(&g, bear) && exiled(&g, aura));
}

/// CR 509.1b — Spectral Grasp's host blocks a third player's creatures, not the Aura's controller's.
#[test]
fn spectral_grasp_reads_who_attacks() {
    for attacker in [0, 2] {
        let mut g = pod(3);
        g.active_player_idx = attacker;
        let wall = ready(&mut g, 1, catalog::hill_giant());
        let aura = ready(&mut g, 0, catalog::spectral_grasp());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(wall);
        let bear = ready(&mut g, attacker, catalog::grizzly_bears());
        assert!(attack(&mut g, bear, 1));
        assert_eq!(block(&mut g, &[(wall, bear)]), attacker == 2);
    }
}

/// Canal Courier slips past when it and another creature attack different players.
#[test]
fn canal_courier_is_unblockable_in_a_split_attack() {
    for other in [1, 2] {
        let mut g = pod(3);
        let courier = ready(&mut g, 0, catalog::canal_courier());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(attack_all(&mut g, &[(courier, 1), (bear, other)]));
        assert_eq!(has(&g, courier, Keyword::Unblockable), other == 2);
    }
}

/// Lost Days: the owner puts it second from the top or on the bottom.
#[test]
fn lost_days_lets_the_owner_place_it() {
    for (answer, from_top) in [(0, 1), (1, 10)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Amount(answer)]);
        cast(&mut g, catalog::lost_days(), &[perm(bear)]);
        assert_eq!(g.players[1].library.iter().position(|c| c.id == bear), Some(from_top));
    }
}

/// Farmstead's ability is the land's: its controller pays and gains, in their own upkeep.
#[test]
fn farmstead_pays_the_lands_controller() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::forest());
    let aura = ready(&mut g, 0, catalog::farmstead());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(land);
    g.players[1].mana_pool.add(Color::White, 2);
    script(&mut g, [yes()]);
    upkeep(&mut g, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 21));
}

/// Firemane Angel gains its life from the graveyard as well.
#[test]
fn firemane_angel_gains_from_the_graveyard() {
    for buried in [false, true] {
        let mut g = pod(2);
        if buried {
            bury(&mut g, 0, catalog::firemane_angel());
        } else {
            ready(&mut g, 0, catalog::firemane_angel());
        }
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(life(&g, 0), 21, "buried: {buried}");
    }
}

/// Grim Javelineer surveils when the creature it named dies, not as it attacks.
#[test]
fn grim_javelineer_surveils_on_the_death() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grim_javelineer());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let buried = |g: &GameState| g.players[0].graveyard.iter().filter(|c| c.definition.name == "Island").count();
    let top = g.players[0].library[0].id;
    script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![top] }]);
    assert!(attack(&mut g, bear, 1));
    assert_eq!((buried(&g), pt(&g, bear)), (0, (3, 2)));
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert_eq!(buried(&g), 1);
}

/// Rhuk picks up what another creature wore as it died.
#[test]
fn rhuk_takes_a_dead_creatures_equipment() {
    let mut g = pod(2);
    let rhuk = ready(&mut g, 0, catalog::rhuk_hexgold_nabber());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let gear = ready(&mut g, 0, catalog::bonesplitter());
    let aura = ready(&mut g, 0, catalog::holy_strength());
    for id in [gear, aura] {
        g.battlefield_find_mut(id).unwrap().attached_to = Some(bear);
    }
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(gear).unwrap().attached_to, Some(rhuk));
    assert!(in_graveyard(&g, 0, aura), "an Aura is no Equipment");
}

/// Unblinking Observer's mana pays a disturb cost, not a creature spell's.
#[test]
fn unblinking_observer_pays_for_disturb() {
    let mut g = pod(2);
    let observer = ready(&mut g, 0, catalog::unblinking_observer());
    let bear = hand(&mut g, 0, catalog::blighted_agent());
    let ghost = bury(&mut g, 0, catalog::baithook_angler());
    g.perform_action(GameAction::ActivateAbility {
        card_id: observer,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    let spell =
        GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(spell).is_err());
    g.perform_action(GameAction::CastDisturb { card_id: ghost, target: None, additional_targets: vec![] })
        .unwrap();
}

/// CR 608.2d — a color or creature type chosen as an instant or sorcery resolves is read by the rest of it.
/// The color had nowhere to go: Wash Out and Searing Rays did nothing.
#[test]
fn cr_608_2d_a_spells_own_choice_is_remembered() {
    for (answer, green_goes) in [(Color::Green, true), (Color::Blue, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let mut burnt = g.clone();
        script(&mut g, [DecisionAnswer::Color(answer)]);
        cast(&mut g, catalog::wash_out(), &[]);
        assert_eq!(in_hand(&g, 1, bear), green_goes);
        script(&mut burnt, [DecisionAnswer::Color(answer)]);
        cast(&mut burnt, catalog::searing_rays(), &[]);
        assert_eq!(life(&burnt, 1), if green_goes { 19 } else { 20 });
    }
    for (kind, dies) in [(CreatureType::Bear, true), (CreatureType::Elf, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let held = hand(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::CreatureType(kind)]);
        cast(&mut g, catalog::tsabos_decree(), &[Target::Player(1)]);
        assert_eq!((on_board(&g, bear), in_hand(&g, 1, held)), (!dies, !dies));
    }
}

/// CR 701.12a — Cultural Exchange swaps any number for as many, all or nothing, between any two players.
#[test]
fn cr_701_12a_cultural_exchange_swaps_equal_sets() {
    let table = || {
        let mut g = pod(3);
        let mine = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::llanowar_elves())];
        let theirs = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::craw_wurm())];
        (g, mine, theirs)
    };
    let seats = |g: &GameState, ids: [CardId; 2]| ids.map(|id| g.battlefield_find(id).unwrap().controller);
    let aim = [Target::Player(0), Target::Player(1)];
    // A headless caster trades every body that gains.
    let (mut g, mine, theirs) = table();
    cast(&mut g, catalog::cultural_exchange(), &aim);
    assert_eq!((seats(&g, mine), seats(&g, theirs)), ([1, 1], [0, 0]));
    let (mut g, mine, theirs) = table();
    script(&mut g, [DecisionAnswer::Cards(vec![mine[1]]), DecisionAnswer::Cards(vec![theirs[1]])]);
    cast(&mut g, catalog::cultural_exchange(), &aim);
    assert_eq!((seats(&g, mine), seats(&g, theirs)), ([0, 1], [1, 0]));
    // Unequal sets, or none, exchange nothing.
    for picks in [vec![vec![mine[1]], vec![]], vec![vec![]]] {
        let (mut g, mine, theirs) = table();
        script(&mut g, picks.into_iter().map(DecisionAnswer::Cards));
        cast(&mut g, catalog::cultural_exchange(), &aim);
        assert_eq!((seats(&g, mine), seats(&g, theirs)), ([0, 0], [1, 1]));
    }
    // Between two opponents, and never one player with themself.
    let (mut g, _, theirs) = table();
    let third = ready(&mut g, 2, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::cultural_exchange(), &[Target::Player(1), Target::Player(1)]));
    script(&mut g, [DecisionAnswer::Cards(vec![theirs[0]]), DecisionAnswer::Cards(vec![third])]);
    cast(&mut g, catalog::cultural_exchange(), &[Target::Player(1), Target::Player(2)]);
    assert_eq!(seats(&g, [theirs[0], third]), [2, 1]);
}

/// Open the Omenpaths: two mana of one color and two of another; Pollen Remedy takes its three.
#[test]
fn omenpaths_and_pollen_remedy_share_out_as_printed() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Red), DecisionAnswer::Color(Color::Red)]);
    let id = hand(&mut g, 0, catalog::open_the_omenpaths());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Red, 3);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: Some(0), x_value: None })
        .unwrap();
    drain_stack(&mut g);
    let split: Vec<u32> = g.players[0].mana_pool.restricted_breakdown().iter().map(|m| m.1).collect();
    assert_eq!(split, [2, 2]);
    let bears: Vec<Target> = (0..3).map(|_| perm(ready(&mut g, 0, catalog::grizzly_bears()))).collect();
    assert!(legal(&g, catalog::pollen_remedy(), &bears));
}

/// CR 601.2h — Kaervek's Spite discards the hand there is; it asked for exactly seven cards.
#[test]
fn cr_601_2h_kaerveks_spite_costs_any_size_of_hand() {
    for held in [0, 2, 8] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        for _ in 0..held {
            hand(&mut g, 0, catalog::island());
        }
        cast(&mut g, catalog::kaerveks_spite(), &[Target::Player(1)]);
        assert!(!on_board(&g, bear) && g.players[0].hand.is_empty());
        assert_eq!(life(&g, 1), 15);
    }
}

/// CR 201.3 — whoever is told to choose a card name chooses it; the engine named the best one itself.
#[test]
fn cr_201_3_a_person_names_the_card() {
    for (def, seat) in [(catalog::tunnel_vision as fn() -> CardDefinition, 0), (catalog::petra_sphinx, 1)] {
        let mut g = pod(2);
        g.players[seat].wants_ui = true;
        g.players[seat].manual_mana = true;
        on_top(&mut g, 1, catalog::craw_wurm());
        let top = on_top(&mut g, 1, catalog::hill_giant());
        if def().is_creature() {
            let sphinx = ready(&mut g, 0, def());
            assert!(activate(&mut g, sphinx, 0, &[Target::Player(1)]) || g.pending_decision.is_some());
        } else {
            let id = hand(&mut g, 0, def());
            flood(&mut g, 0);
            let aim = Some(Target::Player(1));
            g.perform_action(GameAction::CastSpell { card_id: id, target: aim, additional_targets: vec![], mode: None, x_value: None })
                .unwrap();
        }
        if g.pending_decision.is_none() {
            pass_until_asked(&mut g);
        }
        let pending = g.pending_decision.as_ref().unwrap();
        assert_eq!(pending.acting_player(), seat);
        let Decision::NameCard { suggestions, .. } = &pending.decision else { panic!("{:?}", pending.decision) };
        // Your own deck is yours to know; another's library isn't.
        assert_eq!(suggestions.iter().any(|n| n == "Craw Wurm"), seat == 1);
        let name = if seat == 0 { "Craw Wurm" } else { "Hill Giant" };
        g.submit_decision(DecisionAnswer::NamedCard(name.into())).unwrap();
        assert_eq!((in_graveyard(&g, 1, top), in_hand(&g, 1, top)), (seat == 0, seat == 1));
    }
}

/// CR 614.9 — Aegis of Honor turns back the next instant or sorcery damage of the turn, a spell cast after it included.
#[test]
fn cr_614_9_aegis_of_honor_waits_for_a_spell() {
    let mut g = pod(2);
    let aegis = ready(&mut g, 0, catalog::aegis_of_honor());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, aegis, 0, &[]));
    let hit = Effect::DealDamage { to: Selector::Player(crabomination::effect::PlayerRef::Seat(0)), amount: Value::Const(2) };
    resolve(&mut g, &hit, bear, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (18, 20), "a creature isn't a spell");
    for expected in [(18, 17), (15, 17)] {
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        let aim = Some(Target::Player(0));
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: aim, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        assert_eq!((life(&g, 0), life(&g, 1)), expected);
    }
}
