//! CR 400.7 / 607 — a card that leaves exile is a new object: the exiler's
//! "until this leaves" link (`exiled_by`) does not follow it into its next
//! zone, nor into a later exile. Plus a CR 608.2 answer-log leak.

use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn resolve(g: &mut GameState, source: crabomination::card::CardId, target: Option<Target>, e: &Effect) {
    let events = g.resolve_effect(e, &EffectContext::for_ability(source, 0, target)).expect("resolves");
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

/// Foreboding Steamboat exiles a Bear, its attack trigger puts the Bear into
/// the graveyard, and a later exile of that card is a plain exile: the
/// Steamboat leaving doesn't bring it back. (Two 6-seat debug pods, seed
/// 130026 games 10 and 27, found the card still "exiled until the Steamboat
/// leaves" with the Steamboat long gone.)
#[test]
fn cr_400_7_a_card_out_of_exile_loses_its_exilers_link() {
    let mut g = main_phase();
    let boat = g.add_card_to_battlefield(0, catalog::foreboding_steamboat());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let etb = catalog::foreboding_steamboat().triggered_abilities[0].effect.clone();
    resolve(&mut g, boat, None, &etb);
    assert!(g.exile.iter().any(|c| c.id == bear && c.exiled_by.is_some()));
    let to_gy = Effect::Move { what: Selector::CardExiledWithSource, to: ZoneDest::Graveyard };
    resolve(&mut g, boat, None, &to_gy);
    let in_gy = g.players[1].graveyard.iter().find(|c| c.id == bear).expect("in the graveyard");
    assert!(in_gy.exiled_by.is_none() && in_gy.exiled_with.is_none());
    resolve(&mut g, boat, None, &Effect::Move { what: Selector::ExactObjects(vec![bear]), to: ZoneDest::Exile });
    resolve(&mut g, boat, None, &Effect::Destroy { what: Selector::ExactObjects(vec![boat]) });
    assert!(g.exile.iter().any(|c| c.id == bear), "a plain exile: the Steamboat leaving doesn't return it");
}

/// Hostage Taker exiles a Bear; the Bear comes back by another route, is
/// exiled again by something else, and Hostage Taker leaving must not return
/// it (CR 610.3c reads only the object it exiled).
#[test]
fn cr_400_7_a_reexiled_card_does_not_return_with_its_old_exiler() {
    let mut g = main_phase();
    let taker = g.add_card_to_battlefield(0, catalog::hostage_taker());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let etb = catalog::hostage_taker().triggered_abilities[0].effect.clone();
    resolve(&mut g, taker, Some(Target::Permanent(bear)), &etb);
    assert!(g.exile.iter().any(|c| c.id == bear), "the Taker holds it");
    resolve(
        &mut g,
        taker,
        None,
        &Effect::Move {
            what: Selector::ExactObjects(vec![bear]),
            to: ZoneDest::Battlefield { controller: PlayerRef::Seat(1), tapped: false },
        },
    );
    assert!(g.battlefield_find(bear).is_some_and(|c| c.exiled_by.is_none()));
    resolve(&mut g, taker, None, &Effect::Move { what: Selector::ExactObjects(vec![bear]), to: ZoneDest::Exile });
    resolve(&mut g, taker, None, &Effect::Destroy { what: Selector::ExactObjects(vec![taker]) });
    assert!(g.battlefield_find(bear).is_none(), "the Taker's leave returns only what it holds");
}

/// CR 400.7 / 607 — a card cast from exile leaves the link behind with the
/// exile: the Bear a Steamboat held resolves as a new permanent, and when a
/// later effect exiles it, it is not "exiled with" the Steamboat again.
#[test]
fn cr_400_7_a_card_cast_from_exile_is_not_exiled_with_its_old_exiler() {
    use crabomination::game::types::StackItem;
    let mut g = main_phase();
    let boat = g.add_card_to_battlefield(0, catalog::foreboding_steamboat());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    let mut card = g.players[0].hand.pop().unwrap();
    assert_eq!(card.id, bear);
    card.exiled_with = Some(boat);
    card.cast_from_exile = true;
    g.stack.push(StackItem::Spell {
        card: Box::new(card),
        caster: 0,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: 0,
        converged_value: 0,
        mana_spent: 2,
        uncounterable: false,
    });
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "the Bear resolved");
    g.remove_from_battlefield_to_exile(bear);
    let exiled = g.exile.iter().find(|c| c.id == bear).expect("exiled");
    assert_eq!(exiled.exiled_with, None, "a plain exile, not the Steamboat's");
}

/// CR 608.2 — an asked pick whose candidates all left while it waited spends
/// its answer. Yuffie took Lightning Greaves "for as long as you control
/// Yuffie" and asked which Equipment to attach; the steal ended before the
/// answer came back (Clever Concealment phased Yuffie out), the re-run found
/// no Equipment, and the stashed pick leaked (a strict 6-seat debug pod, seed
/// 201019 game 18). Nextest runs each test in its own process, so the strict
/// leak check (read once) is switched on here.
#[test]
fn cr_608_2_a_pick_whose_candidates_left_spends_its_answer() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::game::types::GameAction;
    // SAFETY: set before any thread reads the environment.
    unsafe { std::env::set_var("CRAB_ANSWER_LOG", "strict") };
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let greaves = g.add_card_to_battlefield(1, catalog::lightning_greaves());
    let yuffie = g.add_card_to_hand(0, catalog::yuffie_materia_hunter());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: yuffie, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Yuffie");
    let mut asked = false;
    for _ in 0..20 {
        if let Some(d) = g.pending_decision.as_ref() {
            let answer = match &d.decision {
                Decision::ChooseTarget { .. } => DecisionAnswer::Target(Target::Permanent(greaves)),
                Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
                Decision::ChooseCards { .. } => {
                    // The steal ends before the answer comes back.
                    g.battlefield_find_mut(greaves).unwrap().controller = 1;
                    asked = true;
                    DecisionAnswer::Cards(vec![greaves])
                }
                other => panic!("unexpected ask {other:?}"),
            };
            g.submit_decision(answer).expect("answer");
            continue;
        }
        if g.stack.is_empty() {
            break;
        }
        g.resolve_top_of_stack().expect("resolve");
    }
    assert!(asked, "the Equipment pick was asked");
    assert!(g.pending_decision.is_none());
    assert_eq!(g.battlefield_find(greaves).and_then(|c| c.attached_to), None, "nothing to attach");
}

/// CR 608.2 / 800.4a — a look counts what the caster's opponents have; a seat
/// that leaves while the pick waits takes its permanents out of the count, the
/// re-run looks at nothing, and the logged pick is spent rather than leaked (a
/// strict 5-seat debug pod with concessions, seed 203023 game 5). Found with
/// Florian, whose own count doesn't shrink: "If an opponent loses life and
/// subsequently loses the game ..., Florian's last ability counts that loss of
/// life" (2021-09-24).
#[test]
fn cr_608_2_a_look_that_shrinks_to_nothing_spends_its_pick() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement};
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::{LookExileGrant, Selector, Value};
    use crabomination::game::types::GameAction;
    // SAFETY: set before any thread reads the environment.
    unsafe { std::env::set_var("CRAB_ANSWER_LOG", "strict") };
    let theirs = Value::count(Selector::EachPermanent(SelectionRequirement::ControlledByOpponent));
    for (count, looked) in [(theirs, false), (Value::TotalLifeLostThisTurn(PlayerRef::EachOpponent), true)] {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.players[0].wants_ui = true;
        let top = g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(0, catalog::island());
        g.players[1].life_lost_this_turn = 2;
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let look = g.add_card_to_hand(0, CardDefinition {
            name: "Florian's Look",
            card_types: vec![CardType::Sorcery],
            effect: Effect::LookTopExileOneMayPlay { count, who: PlayerRef::You, grant: LookExileGrant::PlayThisTurn },
            ..Default::default()
        });
        g.perform_action(GameAction::CastSpell { card_id: look, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        g.resolve_top_of_stack().expect("resolve");
        assert!(matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::ChooseCards { .. })));
        g.concede(1);
        g.submit_decision(DecisionAnswer::Cards(vec![top])).expect("answer");
        assert!(g.pending_decision.is_none());
        assert_eq!(g.exile.iter().any(|c| c.id == top), looked, "exiled only if something was looked at");
    }
}

/// The cast route: Hostage Taker exiles a Bear and its controller casts it.
/// The permanent it becomes carries no exile link, so exiled again later and
/// the Taker gone, it stays exiled.
#[test]
fn cr_400_7_a_card_cast_out_of_exile_sheds_its_exile_links() {
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut g = main_phase();
    let taker = g.add_card_to_battlefield(0, catalog::hostage_taker());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let etb = catalog::hostage_taker().triggered_abilities[0].effect.clone();
    resolve(&mut g, taker, Some(Target::Permanent(bear)), &etb);
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast the hostage");
    drain_stack(&mut g);
    let c = g.battlefield_find(bear).expect("on the battlefield");
    assert!(c.exiled_by.is_none() && c.exiled_with.is_none(), "{:?} / {:?}", c.exiled_by, c.exiled_with);
    resolve(&mut g, taker, None, &Effect::Move { what: Selector::ExactObjects(vec![bear]), to: ZoneDest::Exile });
    resolve(&mut g, taker, None, &Effect::Destroy { what: Selector::ExactObjects(vec![taker]) });
    assert!(g.exile.iter().any(|c| c.id == bear));
}

/// CR 608.2 — a resumed asker whose question went moot while it waited spends
/// its stashed answer, whatever arm it is. "You may discard a card. If you do,
/// draw" was answered yes after the hand emptied; the re-run's may stops
/// offering (an unpayable cost) and the yes used to leak into the next may in
/// the same resolution, which then gained 5 life without asking.
#[test]
fn cr_608_2_a_moot_asker_does_not_hand_its_answer_to_the_next() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::Value;
    use crabomination::game::types::GameAction;
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let fodder = g.add_card_to_hand(0, catalog::grizzly_bears());
    let may = |body: Effect| Effect::MayDo { description: "may".into(), body: Box::new(body) };
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Two Mays",
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            may(Effect::Seq(vec![
                Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false },
                Effect::Draw { who: Selector::You, amount: Value::Const(1) },
            ])),
            may(Effect::GainLife { who: Selector::You, amount: Value::Const(5) }),
        ]),
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    assert!(matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::OptionalTrigger { .. })));
    // The hand empties before the answer comes back.
    let pos = g.players[0].hand.iter().position(|c| c.id == fodder).unwrap();
    let card = g.players[0].hand.remove(pos);
    g.players[0].graveyard.push(card);
    let life = g.players[0].life;
    g.submit_decision(DecisionAnswer::Bool(true)).expect("answer");
    assert!(
        matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::OptionalTrigger { .. })),
        "the second may asks for itself"
    );
    g.submit_decision(DecisionAnswer::Bool(false)).expect("decline");
    assert!(g.pending_decision.is_none());
    assert_eq!(g.players[0].life, life, "declined, so no life");
}

/// CR 115.3 / 601.2c — "destroy X target artifacts and/or enchantments" is
/// one instance of "target": X slots, each a different object. A prompting
/// seat's Heliod's Intervention at X = 2 was offered a slot past X, and the
/// first artifact again, without end — a default-pilot 4-seat strict pod
/// (seed 250011 game 21) appended the same Sol Ring 255 times and overflowed
/// the slot count.
#[test]
fn cr_115_3_x_target_slots_stop_at_x_and_never_repeat() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::game::types::GameAction;
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let rocks: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(1, catalog::sol_ring())).collect();
    let heliod = g.add_card_to_hand(0, catalog::heliods_intervention());
    let cast = |g: &mut GameState, extra: Vec<Target>| {
        g.players[0].mana_pool.add(crabomination::mana::Color::White, 2);
        g.players[0].mana_pool.add_colorless(2);
        g.perform_action(GameAction::CastSpell {
            card_id: heliod,
            target: Some(Target::Permanent(rocks[0])),
            additional_targets: extra,
            mode: Some(0),
            x_value: Some(2),
        })
    };
    assert!(cast(&mut g, vec![Target::Permanent(rocks[0])]).is_err(), "the same Sol Ring twice is not two targets");
    g.players[0].mana_pool = Default::default();
    cast(&mut g, vec![]).expect("cast");
    let Some(Decision::ChooseTarget { legal, .. }) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else {
        panic!("the second slot is asked");
    };
    assert!(!legal.contains(&Target::Permanent(rocks[0])), "the first pick is not offered again");
    g.submit_decision(DecisionAnswer::Target(Target::Permanent(rocks[1]))).expect("second target");
    assert!(g.pending_decision.is_none(), "no third slot at X = 2");
    drain_stack(&mut g);
    assert!(g.battlefield_find(rocks[0]).is_none() && g.battlefield_find(rocks[1]).is_none());
    assert!(g.battlefield_find(rocks[2]).is_some());
}

/// CR 601.2c / 115.3 — "destroy X target artifacts" takes exactly X
/// different targets: X = 1 with three is not a cast. The target walker that
/// fills a bot's cast filled all sixteen slots, repeating the first artifact
/// once fresh ones ran out, and the cast path took any count at any X; once
/// repeats were refused, the bot stopped casting By Force at all.
#[test]
fn cr_601_2c_destroy_x_targets_takes_exactly_x_and_a_bot_still_casts_it() {
    for prompting in [false, true] {
        destroy_x_targets_cast_by_a_bot(prompting);
    }
}

/// The body above; `prompting` makes seat 0 a pod seat (`wants_ui`), whose
/// cast fills its slots through the trigger fan-out (`auto_extra_targets_for`)
/// — a "tap / destroy X target" spell still in hand has no stamped X there.
fn destroy_x_targets_cast_by_a_bot(prompting: bool) {
    use crabomination::game::types::GameAction;
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = main_phase();
    g.players[0].wants_ui = prompting;
    let rocks: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(1, catalog::sol_ring())).collect();
    let force = g.add_card_to_hand(0, catalog::by_force());
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    let all: Vec<Target> = rocks.iter().map(|&r| Target::Permanent(r)).collect();
    let mut h = g.clone();
    let over = h.perform_action(GameAction::CastSpell {
        card_id: force, target: Some(all[0].clone()), additional_targets: all[1..].to_vec(), mode: None, x_value: Some(1),
    });
    assert!(over.is_err(), "three targets at X = 1");
    let mut cast = None;
    for _ in 0..12 {
        let Some(a) = HeuristicBot::new().next_action(&g, 0) else { break };
        if let GameAction::CastSpell { card_id, ref target, ref additional_targets, x_value, .. } = a
            && card_id == force
        {
            cast = Some((target.iter().chain(additional_targets).cloned().collect::<Vec<_>>(), x_value));
        }
        g.perform_action(a).expect("the bot's action is legal");
        if cast.is_some() {
            break;
        }
    }
    let (targets, x) = cast.expect("the bot casts By Force");
    assert_eq!(Some(targets.len() as u32), x, "one target per X");
    assert!(targets.iter().all(|t| targets.iter().filter(|u| *u == t).count() == 1), "no repeats");
}

/// CR 709.5 / 105.2 — a Room permanent has only its unlocked doors' mana
/// cost, so a locked Room is colorless and an unlocked red door makes it red.
/// The layer system seeded colors from both doors (a locked Spiked Corridor
/// // Torture Pit read red, and the requirement walker's colorless answer
/// tripped the colour gate's ratchet in a default-pilot 2-seat strict pod,
/// seed 261036 game 7).
#[test]
fn cr_709_5_a_locked_room_is_colorless_and_a_door_colors_it() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::mana::Color;
    let mut g = main_phase();
    let room = g.add_card_to_battlefield(0, catalog::spiked_corridor_torture_pit());
    let red = |g: &GameState| {
        (
            g.computed_permanent(room).expect("on the battlefield").colors.contains(Color::Red),
            g.evaluate_requirement_static(&R::HasColor(Color::Red), &Target::Permanent(room), 0, None),
        )
    };
    assert_eq!(red(&g), (false, false), "locked: no mana cost, no color");
    assert!(g.battlefield_find_mut(room).unwrap().unlock_room_door(false));
    assert_eq!(red(&g), (true, true), "the Corridor's {{R}} colors it");
}

/// CR 709.5 — a Room permanent has only its unlocked doors' names: a locked
/// Room has no name, and unlocking a door gives it that door's name only.
#[test]
fn cr_709_5_a_locked_door_has_no_name() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = main_phase();
    let room = g.add_card_to_battlefield(0, catalog::spiked_corridor_torture_pit());
    let named = |g: &GameState, n: &str| {
        g.evaluate_requirement_static(&R::HasName(n.into()), &Target::Permanent(room), 0, None)
    };
    assert!(!named(&g, "Spiked Corridor") && !named(&g, "Torture Pit"), "locked: no name");
    assert!(g.battlefield_find_mut(room).unwrap().unlock_room_door(false));
    assert!(named(&g, "Spiked Corridor"), "the unlocked door's name");
    assert!(!named(&g, "Torture Pit"), "the locked door's name is still gone");
}

/// CR 709.5 — a static's scope over permanents reads a Room's unlocked
/// doors' mana value: "permanents with mana value 1 or greater have
/// hexproof" skips a locked Room (mana value 0) and covers it once a door
/// is unlocked.
#[test]
fn cr_709_5_a_static_scope_reads_a_rooms_unlocked_mana_value() {
    use crabomination::card::{CardDefinition, CardType, Keyword, SelectionRequirement as R};
    use crabomination::effect::{StaticAbility, StaticEffect};
    let mut g = main_phase();
    g.add_card_to_battlefield(0, CardDefinition {
        name: "Costly Ward",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Permanents with mana value 1 or greater have hexproof.",
            effect: StaticEffect::GrantKeyword {
                applies_to: Selector::EachPermanent(R::ManaValueAtLeast(1).and(R::Enchantment)),
                keyword: Keyword::Hexproof,
            },
        }],
        ..Default::default()
    });
    let room = g.add_card_to_battlefield(0, catalog::spiked_corridor_torture_pit());
    let hexproof = |g: &GameState| g.computed_permanent(room).unwrap().keywords().contains(&Keyword::Hexproof);
    assert!(!hexproof(&g), "locked: mana value 0");
    assert!(g.battlefield_find_mut(room).unwrap().unlock_room_door(false));
    assert!(hexproof(&g), "the Corridor's {{R}}: mana value 1");
}

/// CR 709.4a — a split card has each half's name: Meddling Mage naming
/// "Hit" stops Hit // Run, where comparing the whole printed name let it
/// through.
#[test]
fn cr_709_4a_naming_one_half_of_a_split_card_names_the_card() {
    use crabomination::game::types::GameAction;
    let mut g = main_phase();
    let mage = g.add_card_to_battlefield(1, catalog::meddling_mage());
    g.battlefield_find_mut(mage).unwrap().named_card = Some("Hit".into());
    let hit = g.add_card_to_hand(0, catalog::hit_run());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    let cast = g.perform_action(GameAction::CastSpell { card_id: hit, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None });
    assert!(matches!(cast, Err(GameError::SpellNameLocked)), "{cast:?}");
    // A restricted name ask ("a nonland card name") looks the half up too.
    let half = catalog::lookup_by_name("Run").map(|d| d.name);
    assert_eq!(half, Some("Hit // Run"));
}

/// CR 400.1 / 608.2 — an answer of the wrong shape to a paused resolution is
/// rejected and the ask stands: the resolving card is held off-zone until the
/// resolution resumes, and dropping the ask deleted it (a fuzzed 8-seat pod,
/// seed 487016, answered Trap the Trespassers' option with a mode).
#[test]
fn cr_400_1_a_wrong_shape_answer_leaves_the_resolution_paused() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::Value;
    use crabomination::game::types::GameAction;
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "A May",
        card_types: vec![CardType::Sorcery],
        effect: Effect::MayDo {
            description: "may".into(),
            body: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(3) }),
        },
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Mode(0))).is_err(), "a mode is not a yes/no");
    assert!(
        matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::OptionalTrigger { .. })),
        "the ask is posed again"
    );
    let life = g.players[0].life;
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).expect("answer");
    assert_eq!(g.players[0].life, life + 3);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == spell), "the spell finished resolving");
}

/// CR 603.2 — a cast trigger fires the moment the spell is cast, so a listener
/// the same resolution destroys after casting still triggered: a "whenever you
/// cast a spell, gain 2" creature sees the free cast before the sweep.
#[test]
fn cr_603_2_a_cast_listener_destroyed_later_in_the_resolution_saw_the_cast() {
    use crabomination::card::{CardDefinition, CardType, TriggeredAbility};
    use crabomination::effect::{EventKind, EventScope, EventSpec, Value};
    let mut g = main_phase();
    let watcher = g.add_card_to_battlefield(0, CardDefinition {
        name: "Cast Watcher",
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
            effect: Effect::GainLife { who: Selector::You, amount: Value::Const(2) },
        }],
        ..Default::default()
    });
    let freebie = g.add_card_to_exile(0, CardDefinition {
        name: "Freebie",
        card_types: vec![CardType::Sorcery],
        effect: Effect::Noop,
        ..Default::default()
    });
    let life = g.players[0].life;
    let effect = Effect::Seq(vec![
        Effect::CastExiledFree { what: Selector::ExactObjects(vec![freebie]) },
        Effect::Destroy { what: Selector::ExactObjects(vec![watcher]) },
    ]);
    resolve(&mut g, watcher, None, &effect);
    assert!(g.battlefield_find(watcher).is_none(), "destroyed");
    assert_eq!(g.players[0].life, life + 2, "the cast was seen before the sweep");
}

/// CR 122.2 — Me, the Immortal keeps its counters outside a hand or library,
/// so cast from the graveyard it enters already carrying a keyword counter,
/// and the whole-board keyword gate must see it (its debug audit fired in a
/// bot's look-ahead in a fuzzed 5-seat pod, seed 469022: a vigilance counter
/// on Me after a cleanup had cleared the gate).
#[test]
fn cr_122_2_a_card_entering_with_its_keyword_counters_arms_the_board_gate() {
    use crabomination::card::Keyword;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut g = main_phase();
    let me = g.add_card_to_graveyard(0, catalog::me_the_immortal());
    g.players[0].graveyard.iter_mut().find(|c| c.id == me).unwrap().keyword_counters.add(Keyword::Vigilance, 1);
    g.add_card_to_hand(0, catalog::island());
    g.add_card_to_hand(0, catalog::island());
    let _ = g.do_cleanup(&mut Vec::new());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for c in [Color::Green, Color::Blue, Color::Red] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastFlashback { card_id: me, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Me from the graveyard");
    drain_stack(&mut g);
    assert!(g.battlefield_find(me).is_some_and(|c| !c.keyword_counters.is_empty()), "entered with its counter");
    // A whole-board keyword ask (the cumulative-upkeep gate).
    let _ = g.process_cumulative_upkeep();
}

/// CR 704.5m — Minimus Containment ("enchant nonland permanent") on a
/// creature that an Aura then makes a land is put into its owner's
/// graveyard by the sweep that follows (a fuzzed 6-seat pod, seed 710168
/// game 7: Imprisoned in the Moon on a contained Drakuseth). CR 613.7d — the
/// resolving Aura's timestamp is its entry time; that sweep ran before the
/// event dispatch stamped it, so it read as older than Minimus. (Imprisoned
/// itself can't enchant a Treasure; a bare "it's a land" Aura stands in.)
#[test]
fn cr_704_5m_an_aura_whose_host_became_a_land_is_shed() {
    let mut g = main_phase();
    // Drawn before the others: an unstamped object's timestamp falls back to
    // its id, which is then older than Minimus Containment's.
    use crabomination::card::{CardDefinition, CardType, EnchantmentSubtype, EquipBonus, Subtypes};
    let moon = g.add_card_to_hand(0, CardDefinition {
        name: "Land Shroud",
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        effect: Effect::Attach {
            what: Selector::This,
            to: crabomination::effect::shortcut::target_filtered(crabomination::card::SelectionRequirement::Permanent),
        },
        equipped_bonus: Some(EquipBonus { set_card_types: Some(vec![CardType::Land]), ..Default::default() }),
        ..Default::default()
    });
    let host = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let minimus = g.add_card_to_battlefield(1, catalog::minimus_containment());
    g.battlefield_find_mut(minimus).unwrap().attached_to = Some(host);
    g.check_state_based_actions();
    assert!(g.battlefield_find(minimus).is_some(), "a contained creature is a legal host");
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: moon,
        target: Some(Target::Permanent(host)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    while !g.stack.is_empty() {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).expect("pass");
    }
    assert!(g.battlefield_find(minimus).is_none(), "the host is a land now");
}

/// CR 613.7d — a permanent's timestamp is the time it entered, already as it
/// enters: before the event dispatch runs, a token is newer than everything
/// on the battlefield. Unstamped, it read as its `CardId`, which in a long
/// game is far behind the timestamp counter (tokens, persist / undying
/// returns, a played land and an opening-hand start all were).
#[test]
fn cr_613_7d_an_entering_permanent_is_timestamped_before_dispatch() {
    use crabomination::effect::Value;
    let mut g = main_phase();
    for _ in 0..1000 {
        g.next_timestamp(); // a long game's worth of effects
    }
    let wall = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.resolve_effect(
        &Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::Const(1),
            definition: std::sync::Arc::new(crabomination_base::tokens::fractal_token()),
        },
        &EffectContext::for_ability(src, 0, None),
    )
    .expect("resolves");
    let token = g.battlefield.iter().find(|c| c.definition.name == "Fractal").unwrap().id;
    let ts = |id| g.battlefield_find(id).unwrap().object_timestamp();
    assert!(ts(token) > ts(wall) && ts(token) > ts(src), "newest on entry");
}

/// CR 610.3 — "exile it until this leaves the battlefield" aimed at the
/// source itself: the leave IS the exile, so the return follows at once (a
/// fuzzed 5-seat audit-build pod, seed 740008 game 7: Aboleth Spawn copied
/// Constricting Sliver's trigger and aimed it at the Sliver, which then sat
/// in exile for good — its leave hook ran before the link was made).
#[test]
fn cr_610_3_a_source_that_exiles_itself_until_it_leaves_comes_back() {
    let mut g = main_phase();
    let sliver = g.add_card_to_battlefield(0, catalog::constricting_sliver());
    resolve(
        &mut g,
        sliver,
        None,
        &Effect::ExileUntilSourceLeaves {
            what: Selector::ExactObjects(vec![sliver]),
            return_to: crabomination::card::ExileReturnZone::Battlefield,
        },
    );
    assert!(g.exile.iter().all(|c| c.definition.name != "Constricting Sliver"), "not left in exile");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Constricting Sliver"), "back on the battlefield");
}

/// CR 704.3 — no state-based sweep while a resolution is paused on its next
/// ask: Pox Plague's seat 0 sacrificed the land under seat 1's Spreading
/// Seas, the post-answer sweep put the Seas in the graveyard under seat 1's
/// pending pick, the pick was refused every round and the game froze (cube
/// seed 830002, eight "stuck" games).
#[test]
fn cr_704_3_pox_plague_takes_the_offered_sacrifice() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::game::types::GameAction;
    let mut g = main_phase();
    for s in 0..2 {
        g.players[s].wants_ui = true;
        for _ in 0..6 {
            g.add_card_to_battlefield(s, catalog::swamp());
        }
    }
    // Seat 1's Spreading Seas on one of seat 0's lands.
    let land = g.battlefield.iter().find(|c| c.controller == 0).unwrap().id;
    let seas = g.add_card_to_battlefield(1, catalog::spreading_seas());
    g.battlefield_find_mut(seas).unwrap().attached_to = Some(land);
    let plague = g.add_card_to_hand(0, catalog::pox_plague());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 5);
    g.perform_action(GameAction::CastSpell { card_id: plague, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    for _ in 0..20 {
        let Some(d) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.resolve_top_of_stack().expect("resolve");
            continue;
        };
        let answer = match &d.decision {
            // Seat 0 gives up the land under the Seas; seat 1 the Seas.
            Decision::ChooseCards { candidates, min, .. } => {
                let mut ids: Vec<_> = candidates.iter().map(|c| c.0).collect();
                ids.sort_by_key(|id| !(*id == land || *id == seas));
                DecisionAnswer::Cards(ids.into_iter().take(*min as usize).collect())
            }
            Decision::Discard { .. } => DecisionAnswer::Discard(vec![]),
            other => panic!("unexpected ask {other:?}"),
        };
        let shown = format!("{:?}", d.decision);
        g.submit_decision(answer).unwrap_or_else(|e| panic!("{e:?} answering {shown}"));
    }
    for s in 0..2 {
        assert!(g.battlefield.iter().filter(|c| c.controller == s).count() <= 4, "seat {s} gave up half");
    }
}

/// CR 800.4a / 800.4h — Master Warcraft's caster leaves before declare
/// attackers: the declaration goes back to the active player. The chooser
/// stayed set and the step handed priority to the departed seat (an 8-seat
/// pod under concessions, seed 817083 game 7).
#[test]
fn cr_800_4a_a_departed_combat_chooser_hands_the_declaration_back() {
    use crabomination::game::types::{Attack, AttackTarget, GameAction};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let mw = g.add_card_to_hand(1, catalog::master_warcraft());
    g.players[1].mana_pool.add(crabomination::mana::Color::Red, 4);
    g.step = TurnStep::BeginCombat;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: mw, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast on another seat's turn");
    drain_stack(&mut g);
    assert_eq!(g.combat_chooser, Some(1));
    g.concede(1);
    assert_eq!(g.combat_chooser, None, "the chooser left");
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.player_with_priority(), 0, "the active player declares");
    g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(2) }]).expect("declares");
    assert_eq!(g.attacking.len(), 1);
}

/// CR 400.7 — an "enchant player" Aura exiled by an effect is a new object
/// in exile, attached to nobody. `move_card_to` cleared the creature-side
/// attachment only, so Urza's Ruinous Blast left Curse of Clinging Webs
/// attached to its player in exile (pod seed 819001, the CR 400.7 invariant).
#[test]
fn cr_400_7_an_exiled_curse_is_attached_to_no_player() {
    let mut g = main_phase();
    let curse = g.add_card_to_battlefield(0, catalog::curse_of_clinging_webs());
    g.battlefield_find_mut(curse).unwrap().attached_to_player = Some(1);
    let blast = g.add_card_to_hand(0, catalog::urzas_ruinous_blast());
    g.add_card_to_battlefield(0, catalog::urza_lord_high_artificer());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 5);
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: blast, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast with a legendary creature out");
    drain_stack(&mut g);
    let exiled = g.exile.iter().find(|c| c.id == curse).expect("exiled");
    assert_eq!(exiled.attached_to_player, None, "a new object, attached to no one");
}

/// CR 400.7 / 406.3 / 903.9a — a commander exiled face down (off its library,
/// after its owner declined the CR 903.9b redirect) goes home a new, face-up
/// object. It used to arrive face down (pod seed 818221 game 19).
#[test]
fn cr_903_9a_a_face_down_exiled_commander_goes_home_face_up() {
    let mut g = main_phase();
    let cmd = g.seat_commanders(0, vec![catalog::grizzly_bears()])[0];
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let mut card = g.players[0].command.remove(pos);
    card.face_down = true;
    g.exile.push(card);
    g.check_state_based_actions();
    let home = g.players[0].command.iter().find(|c| c.id == cmd).expect("home");
    assert!(!home.face_down, "face up in the command zone");
}

fn cast_semesters_end(g: &mut GameState, target: crabomination::card::CardId) {
    let id = g.add_card_to_hand(0, catalog::semesters_end());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 4);
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(target)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(g);
}

fn to_end_step(g: &mut GameState) {
    while g.step != TurnStep::End {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).expect("pass");
    }
    drain_stack(g);
}

/// CR 400.7 / 903.9a — Semester's End exiles a commander, which goes home;
/// at the end step its delayed return finds nothing in exile. It used to put
/// the "additional counter" on the card in the command zone (pod seed 818238).
#[test]
fn cr_400_7_semesters_end_leaves_a_commander_that_went_home_alone() {
    let mut g = main_phase();
    let cmd = g.seat_commanders(0, vec![catalog::grizzly_bears()])[0];
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    // Unasked, a seat would leave it to come back.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    cast_semesters_end(&mut g, cmd);
    g.check_state_based_actions();
    assert!(g.players[0].command.iter().any(|c| c.id == cmd), "home under CR 903.9a");
    to_end_step(&mut g);
    let home = g.players[0].command.iter().find(|c| c.id == cmd).expect("still home");
    assert!(home.counters.is_empty(), "no counter on the new object");
    assert!(g.battlefield_find(cmd).is_none());
}

/// CR 400.7 — Flickerwisp's end-step "return that card" names the card it
/// exiled: one that left exile meanwhile (here to a graveyard; a commander
/// going home is the same move) is a new object and stays put.
#[test]
fn cr_400_7_flickerwisp_returns_only_a_card_still_in_exile() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wisp = g.add_card_to_battlefield(0, catalog::flickerwisp());
    let etb = catalog::flickerwisp().triggered_abilities[0].effect.clone();
    resolve(&mut g, wisp, Some(Target::Permanent(bear)), &etb);
    assert!(g.exile.iter().any(|c| c.id == bear));
    let away = Effect::Move {
        what: crabomination::effect::Selector::ExactObjects(vec![bear]),
        to: crabomination::effect::ZoneDest::Graveyard,
    };
    resolve(&mut g, wisp, None, &away);
    to_end_step(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "left exile: a new object");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear));
}

/// Semester's End returns each card "under its owner's control" — a stolen
/// creature comes back to its owner, with its +1/+1 counter.
#[test]
fn semesters_end_returns_a_stolen_creature_to_its_owner() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().controller = 0;
    cast_semesters_end(&mut g, bear);
    to_end_step(&mut g);
    let back = g.battlefield_find(bear).expect("returned");
    assert_eq!(back.controller, 1, "its owner's control");
    assert_eq!(back.counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
}

/// The flicker family, by Oracle: "return it ... at the beginning of the next
/// end step" adds no counter (Turn to Mist, Liberate, Abuelo, Yorion and 20
/// more were giving a +1/+1 counter); Teferi's Time Twist's counter needs it to
/// enter as a creature; Semester's End's loyalty counter a planeswalker.
#[test]
fn flickers_add_only_the_counter_their_oracle_prints() {
    use crabomination::card::CounterType;
    type Factory = fn() -> crabomination::card::CardDefinition;
    let bears: Factory = catalog::grizzly_bears;
    let cases: Vec<(&str, Factory, Factory, CounterType, u32)> = vec![
        ("Turn to Mist", catalog::turn_to_mist, bears, CounterType::PlusOnePlusOne, 0),
        ("Liberate", catalog::liberate, bears, CounterType::PlusOnePlusOne, 0),
        ("Teferi's Time Twist", catalog::teferis_time_twist, bears, CounterType::PlusOnePlusOne, 1),
        ("Teferi's Time Twist", catalog::teferis_time_twist, catalog::sol_ring, CounterType::PlusOnePlusOne, 0),
        ("Teferi's Time Twist", catalog::teferis_time_twist, catalog::jace_beleren, CounterType::Loyalty, 3),
        ("Semester's End", catalog::semesters_end, catalog::jace_beleren, CounterType::Loyalty, 4),
    ];
    for (name, spell, what, kind, want) in cases {
        let mut g = main_phase();
        let target = g.add_card_to_battlefield(0, what());
        let id = g.add_card_to_hand(0, spell());
        g.players[0].mana_pool.add(crabomination::mana::Color::White, 4);
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 4);
        g.perform_action(crabomination::game::types::GameAction::CastSpell {
            card_id: id, target: Some(Target::Permanent(target)), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect(name);
        drain_stack(&mut g);
        assert!(g.battlefield_find(target).is_none(), "{name}: exiled");
        to_end_step(&mut g);
        let back = g.battlefield_find(target).unwrap_or_else(|| panic!("{name}: returned"));
        assert_eq!(back.counter_count(kind), want, "{name} on {}", back.definition.name);
    }
}

/// CR 404.2 — a graveyard is a face-up pile: a processor cost (Void
/// Attendant) that takes a face-down exiled card (a hideaway pick) puts it
/// there face up. It arrived face down (pod seed 818272).
#[test]
fn cr_404_2_a_processed_face_down_card_lands_face_up() {
    let mut g = main_phase();
    let va = g.add_card_to_battlefield(0, catalog::void_attendant());
    let hidden = g.add_card_to_library(1, catalog::grizzly_bears());
    let pos = g.players[1].library.iter().position(|c| c.id == hidden).unwrap();
    let mut card = g.players[1].library.remove(pos);
    card.face_down = true;
    g.exile.push(card);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.perform_action(crabomination::game::types::GameAction::ActivateAbility {
        card_id: va, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("process");
    let gy = g.players[1].graveyard.iter().find(|c| c.id == hidden).expect("processed");
    assert!(!gy.face_down, "face up in the graveyard");
}

/// CR 712.6a — a disturbed DFC bounced to a hand is its front face there
/// (Evacuation took a Generous Soul back as its back face, pod seed 818288).
#[test]
fn cr_712_6a_a_bounced_disturb_back_face_is_its_front_in_hand() {
    let mut g = main_phase();
    let beggar = g.add_card_to_graveyard(0, catalog::beloved_beggar());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 6);
    g.perform_action(crabomination::game::types::GameAction::CastDisturb {
        card_id: beggar, target: None, additional_targets: vec![],
    })
    .expect("disturb");
    drain_stack(&mut g);
    assert!(g.battlefield_find(beggar).is_some_and(|c| c.transformed), "Generous Soul");
    resolve(&mut g, beggar, None, &Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) });
    let held = g.players[0].hand.iter().find(|c| c.id == beggar).expect("bounced");
    assert!(!held.transformed);
    assert_eq!(held.definition.name, "Beloved Beggar");
}

/// CR 400.7 / 608.2b — a trigger aimed at a commander that went home before
/// it resolved puts no counter on the card in the command zone (Omo's token
/// copies' "everything counter" did, pod seed 818308). Only a plane counts
/// counters there (CR 901.7).
#[test]
fn cr_400_7_a_counter_aimed_at_a_commander_gone_home_is_lost() {
    let mut g = main_phase();
    let cmd = g.seat_commanders(0, vec![catalog::grizzly_bears()])[0];
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    resolve(
        &mut g,
        src,
        Some(Target::Permanent(cmd)),
        &Effect::AddCounter {
            what: Selector::Target(0),
            kind: crabomination::card::CounterType::PlusOnePlusOne,
            amount: crabomination::effect::Value::Const(1),
        },
    );
    let home = g.players[0].command.iter().find(|c| c.id == cmd).expect("home");
    assert!(home.counters.is_empty());
}

/// CR 400.7 — an "as this enters, choose a creature type" answer belongs to
/// the permanent: bounced, the card in hand holds none, and the next object
/// asks again (a bounced Unclaimed Territory kept its Knight, pod seed 818500).
#[test]
fn cr_400_7_a_bounced_permanent_forgets_its_chosen_type() {
    let mut g = main_phase();
    let banner = g.add_card_to_battlefield(0, catalog::vanquishers_banner());
    g.battlefield_find_mut(banner).unwrap().chosen_creature_type = Some(crabomination::card::CreatureType::Human);
    resolve(&mut g, banner, None, &Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) });
    let held = g.players[0].hand.iter().find(|c| c.id == banner).expect("bounced");
    assert_eq!(held.chosen_creature_type, None);
}

/// CR 400.7 / 717 — a Class's level is battlefield-only: destroyed, it is a
/// level-less card in the graveyard (Fortune Teller's Talent sat there at
/// level 1, pod seed 818500).
#[test]
fn cr_716_a_destroyed_class_has_no_level_in_the_graveyard() {
    let mut g = main_phase();
    let class = g.add_card_to_battlefield(0, catalog::fortune_tellers_talent());
    g.battlefield_find_mut(class).unwrap().class_level = 2;
    let mut events = Vec::new();
    g.destroy_permanent(class, false, &mut events);
    let gy = g.players[0].graveyard.iter().find(|c| c.id == class).expect("destroyed");
    assert_eq!(gy.class_level, 0);
}

/// CR 702.95e — a paired creature that leaves the battlefield is unpaired: a
/// bounced Cathodion kept its soulbond link in hand (pod seed 818500).
#[test]
fn cr_702_95e_a_bounced_partner_is_unpaired() {
    let mut g = main_phase();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(a).unwrap().soulbond_partner = Some(b);
    g.battlefield_find_mut(b).unwrap().soulbond_partner = Some(a);
    resolve(&mut g, a, None, &Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) });
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == a).expect("bounced").soulbond_partner, None);
}

/// CR 702.95e — another player gaining control of either creature unpairs
/// them, and the pair stays broken when control comes back.
#[test]
fn cr_702_95e_a_stolen_partner_is_unpaired_for_good() {
    let mut g = main_phase();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(a).unwrap().soulbond_partner = Some(b);
    g.battlefield_find_mut(b).unwrap().soulbond_partner = Some(a);
    resolve(&mut g, a, Some(Target::Permanent(b)), &Effect::GainControl {
        what: Selector::Target(0),
        to: Some(PlayerRef::Seat(1)),
        duration: crabomination::effect::Duration::EndOfTurn,
    });
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(b).unwrap().controller, 1);
    assert!([a, b].iter().all(|id| g.battlefield_find(*id).unwrap().soulbond_partner.is_none()));
    g.battlefield_find_mut(b).unwrap().controller = 0;
    g.check_state_based_actions();
    assert!([a, b].iter().all(|id| g.battlefield_find(*id).unwrap().soulbond_partner.is_none()), "stays broken");
}

/// CR 302.6 — summoning sickness is about control since the turn began, so a
/// skipped untap step lifts it all the same: the skip kept the seat out of
/// the untap loop that clears it (a pod's Kotori stayed sick all turn, seed
/// 818652, the CR 302.6 turn-boundary invariant).
#[test]
fn cr_302_6_a_skipped_untap_step_still_lifts_sickness() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().summoning_sick = true;
    let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    resolve(&mut g, src, None, &Effect::SkipPlayerUntapStep { player: PlayerRef::Seat(0) });
    g.do_untap();
    assert!(!g.battlefield_find(bear).unwrap().summoning_sick);
}

/// Push a trigger aimed at `target` / `rest` (CR 608.2b's "when it was
/// targeted" is now), let `meanwhile` change the board, then resolve it.
fn push_then_resolve(
    g: &mut GameState,
    src: crabomination::card::CardId,
    body: Effect,
    target: Target,
    rest: Vec<Target>,
    meanwhile: impl FnOnce(&mut GameState),
) {
    let item = crabomination::game::types::TriggerPush::new(src, 0, body)
        .target(Some(target))
        .additional_targets(rest)
        .build();
    g.push_stack(item);
    meanwhile(g);
    drain_stack(g);
}

/// A two-slot trigger body: a counter on target land, then exile target
/// creature (slot 1).
fn mark_land_exile_creature() -> Effect {
    use crabomination::card::SelectionRequirement as R;
    Effect::Seq(vec![
        Effect::AddCounter {
            what: Selector::TargetFiltered { slot: 0, filter: R::Land },
            kind: crabomination::card::CounterType::PlusOnePlusOne,
            amount: crabomination::effect::Value::Const(1),
        },
        Effect::Move { what: Selector::TargetFiltered { slot: 1, filter: R::Creature }, to: ZoneDest::Exile },
    ])
}

/// CR 608.2b — "a target that's no longer in the zone it was in when it was
/// targeted is illegal", for a trigger's later slots too: the slot-1 creature
/// died, so the exile finds nothing (it used to exile the card from the
/// graveyard — Omo's counter reached a commander gone home the same way),
/// while the still-legal land slot resolves.
#[test]
fn cr_608_2b_a_later_trigger_slot_that_left_its_zone_is_illegal() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    push_then_resolve(&mut g, src, mark_land_exile_creature(), Target::Permanent(land), vec![Target::Permanent(bear)], |g| {
        g.destroy_permanent(bear, false, &mut Vec::new());
    });
    assert_eq!(g.battlefield_find(land).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "not exiled from the graveyard");
}

/// CR 608.2b — an ability is removed only if EVERY target is illegal: slot 0
/// names a player who has left the game, slot 1's creature is still there and
/// is exiled. The trigger used to be removed whole on its first slot.
#[test]
fn cr_608_2b_a_trigger_with_one_legal_target_left_still_resolves() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let body = Effect::Seq(vec![
        Effect::LoseLife { who: Selector::Target(0), amount: crabomination::effect::Value::Const(1) },
        Effect::Move {
            what: Selector::TargetFiltered { slot: 1, filter: crabomination::card::SelectionRequirement::Creature },
            to: ZoneDest::Exile,
        },
    ]);
    push_then_resolve(&mut g, src, body, Target::Player(2), vec![Target::Permanent(bear)], |g| {
        g.concede(2);
    });
    assert!(g.exile.iter().any(|c| c.id == bear), "the legal target is exiled");
}

/// CR 608.2b — a trigger's "exile target creature" whose creature died in
/// response does nothing: the creature card in the graveyard is a new object,
/// though it still matches "creature". The move used to find it there and
/// exile it from the graveyard.
#[test]
fn cr_608_2b_a_trigger_target_that_died_is_not_exiled_from_the_graveyard() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let exile = Effect::Move {
        what: Selector::TargetFiltered { slot: 0, filter: crabomination::card::SelectionRequirement::Creature },
        to: ZoneDest::Exile,
    };
    push_then_resolve(&mut g, src, exile, Target::Permanent(bear), vec![], |g| {
        g.destroy_permanent(bear, false, &mut Vec::new());
    });
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "still in the graveyard");
}

/// CR 704.5m / 800.4a — a Curse on a player who leaves the game is attached
/// to no player, so it goes to its owner's graveyard. Curses stayed on the
/// battlefield on a departed seat (pod seed 819008, the new Aura invariant).
#[test]
fn cr_704_5m_a_curse_on_a_departed_player_goes_to_the_graveyard() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let curse = g.add_card_to_battlefield(0, catalog::curse_of_clinging_webs());
    g.battlefield_find_mut(curse).unwrap().attached_to_player = Some(2);
    g.concede(2);
    g.perform_action(crabomination::game::types::GameAction::PassPriority).expect("pass");
    assert!(g.battlefield_find(curse).is_none(), "shed");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == curse));
}


/// CR 303.4f — a token copy of an Aura enters attached to something it can
/// enchant: Ondu Spiritdancer's copy of Ellivere's Virtuous Role goes on a
/// creature not already wearing one (CR 704.5z would bin the older). It used
/// to lie unattached, and copied Roles piled up to a pod's board cap (961 of
/// them, seed 29761 game 646).
#[test]
fn cr_303_4f_a_token_copy_of_an_aura_enters_attached() {
    let mut g = multi_player_game(2);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, catalog::ondu_spiritdancer());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ellivere = g.add_card_to_hand(0, catalog::ellivere_of_the_wild_court());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: ellivere,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let hosts: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Virtuous").map(|c| c.attached_to).collect();
    assert_eq!(hosts.len(), 2, "{hosts:?}");
    assert!(hosts.iter().all(Option::is_some) && hosts[0] != hosts[1], "two hosts: {hosts:?}");
}

/// CR 303.4f / 303.4a — a token copy of an "enchant player" Aura enters
/// enchanting a player: Ondu Spiritdancer's copy of Curse of Opulence lands
/// on an opponent. It found no permanent host and was binned (CR 303.4g).
#[test]
fn cr_303_4f_a_token_copy_of_a_curse_enchants_a_player() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, catalog::ondu_spiritdancer());
    let curse = g.add_card_to_hand(0, catalog::curse_of_opulence());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: curse,
        target: Some(Target::Player(2)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    g.check_state_based_actions();
    let seats: Vec<_> =
        g.battlefield.iter().filter(|c| c.definition.name == "Curse of Opulence").map(|c| c.attached_to_player).collect();
    assert_eq!(seats.len(), 2, "the original and its copy: {seats:?}");
    assert!(seats.iter().all(|s| s.is_some_and(|s| s != 0)), "both on opponents: {seats:?}");
}

/// CR 303.4f / 303.4a — a Curse card a plain "return it to the battlefield"
/// puts there enchants a player its controller chooses (headless: an
/// opponent, the highest life first).
#[test]
fn cr_303_4f_a_curse_returned_to_the_battlefield_enchants_an_opponent() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.players[1].life = 30;
    let curse = g.add_card_to_graveyard(0, catalog::curse_of_opulence());
    let ctx = EffectContext::for_ability(curse, 0, Some(Target::Permanent(curse)));
    let back = Effect::Move { what: Selector::Target(0), to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } };
    g.resolve_effect(&back, &ctx).expect("return");
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(curse).and_then(|c| c.attached_to_player), Some(1));
}

/// CR 704.5m / 303.4g — an Aura token attached to nothing is put into the
/// graveyard (the orphan sweep spared it, as it spares a printed Aura the
/// engine can't attach).
#[test]
fn cr_704_5m_an_unattached_aura_token_goes_to_the_graveyard() {
    use crabomination::card::{CardType, EnchantmentSubtype, Subtypes, TokenDefinition};
    let mut g = main_phase();
    let aura = TokenDefinition {
        name: "Test Role".into(),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Role], ..Default::default() },
        ..Default::default()
    };
    let tok = g.add_token_to_battlefield(0, &aura);
    g.check_state_based_actions();
    assert!(g.battlefield_find(tok).is_none(), "binned");
}

/// CR 605.3b / 106.6 — a payment whose ordinary auto-tap falls short retries
/// with spend-restricted sources (Unclaimed Territory) from the snapshot; a
/// Treasure the short attempt sacrificed can't be untapped, so its mana stays
/// in the pool and its sacrifice stands. The retry used to drop both: the
/// Treasure sat in a graveyard (pod seed 819163) and its mana was lost, so
/// this cast failed.
#[test]
fn cr_605_3b_a_treasure_sacrificed_by_a_short_auto_tap_still_pays() {
    let mut g = main_phase();
    let territory = g.add_card_to_battlefield(0, catalog::unclaimed_territory());
    g.battlefield_find_mut(territory).unwrap().chosen_creature_type = Some(crabomination::card::CreatureType::Beast);
    let tok = EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
    g.resolve_effect(
        &Effect::CreateToken {
            who: PlayerRef::You,
            count: crabomination::card::Value::ONE,
            definition: std::sync::Arc::new(crabomination::game::effects::treasure_token()),
        },
        &tok,
    )
    .unwrap();
    let treasure = g.battlefield.iter().find(|c| c.definition.name == "Treasure").unwrap().id;
    // {G}{G}: the Territory's {C} can't help, so the ordinary attempt taps the
    // Treasure, comes up a pip short, and the restricted retry runs.
    let beast = g.add_card_to_hand(0, catalog::kalonian_tusker());
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: beast, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Territory + Treasure pay {G}{G}");
    assert!(g.battlefield_find(treasure).is_none() && !g.players[0].graveyard.iter().any(|c| c.id == treasure));
}

/// CR 506.4 — a combatant that stops being a creature is removed from combat
/// at once, even while another player's ask is still pending: Klothys lost
/// devotion to a Butcher of Malakir sacrifice and kept attacking as an
/// enchantment, because the answer's sweep waited on the next asker (pod
/// seed 819257, the CR 506.4 invariant).
#[test]
fn cr_506_4_a_god_that_loses_devotion_leaves_combat_while_an_ask_is_pending() {
    use crabomination::decision::DecisionAnswer;
    use crabomination::game::types::{Attack, AttackTarget, GameAction};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    let klothys = g.add_card_to_battlefield(0, catalog::klothys_god_of_destiny());
    g.add_card_to_battlefield(0, catalog::leatherback_baloth());
    let tusker = g.add_card_to_battlefield(0, catalog::kalonian_tusker());
    // Two, so the second asker has a real choice to wait on.
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let butcher = g.add_card_to_battlefield(2, catalog::butcher_of_malakir());
    g.clear_sickness(klothys);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: klothys, target: AttackTarget::Player(2) }]))
        .expect("Klothys attacks at devotion 7");
    for player in g.players.iter_mut().take(3) {
        player.wants_ui = true;
    }
    g.destroy_permanent(butcher, false, &mut Vec::new());
    g.priority.player_with_priority = 2;
    for _ in 0..8 {
        if g.pending_decision.is_some() || g.stack.is_empty() {
            break;
        }
        let p = g.player_with_priority();
        g.priority.player_with_priority = p;
        let _ = g.perform_action(GameAction::PassPriority);
    }
    // The first asker sacrifices the Tusker; the second ask is left pending.
    let mut answered = false;
    for _ in 0..2 {
        let Some(pd) = g.pending_decision.as_ref() else { break };
        if let crabomination::decision::Decision::ChooseTarget { legal, .. } = &pd.decision
            && legal.contains(&Target::Permanent(tusker))
        {
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(tusker))))
                .expect("sacrifice the Tusker");
            answered = true;
            break;
        }
        let first = match &pd.decision {
            crabomination::decision::Decision::ChooseTarget { legal, .. } => legal[0].clone(),
            _ => break,
        };
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(first))).expect("answer");
    }
    assert!(answered, "the Tusker's controller was asked");
    assert!(g.battlefield_find(tusker).is_none());
    assert!(!g.attacking.iter().any(|a| a.attacker == klothys), "Klothys left combat");
}

/// A free sorcery around a two-slot body, cast at `target` / `rest`, with
/// `meanwhile` run while it is on the stack.
fn cast_then_resolve(
    g: &mut GameState,
    body: Effect,
    target: Target,
    rest: Vec<Target>,
    meanwhile: impl FnOnce(&mut GameState),
) {
    use crabomination::card::{CardDefinition, CardType};
    let spell = g.add_card_to_hand(
        0,
        CardDefinition { name: "Two-Slot Sorcery", card_types: vec![CardType::Sorcery], effect: body, ..Default::default() },
    );
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(target),
        additional_targets: rest,
        mode: None,
        x_value: None,
    })
    .expect("cast");
    meanwhile(g);
    drain_stack(g);
}

/// CR 608.2b — a SPELL's later slot that left the battlefield is illegal and
/// the spell does nothing to it, while its legal land slot resolves: the
/// dead creature's card stays in the graveyard (the exile used to find it
/// there — only slot 0 carried a "was on the battlefield" mark).
#[test]
fn cr_608_2b_a_later_spell_slot_that_left_its_zone_is_illegal() {
    let mut g = main_phase();
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    cast_then_resolve(&mut g, mark_land_exile_creature(), Target::Permanent(land), vec![Target::Permanent(bear)], |g| {
        g.destroy_permanent(bear, false, &mut Vec::new());
    });
    assert_eq!(g.battlefield_find(land).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "not exiled from the graveyard");
}

/// CR 608.2b — the mark is per slot, so a spell whose FIRST target is a
/// player still re-checks its creature slot: the player loses the life, the
/// creature that died in response is not exiled from the graveyard.
#[test]
fn cr_608_2b_a_spell_aimed_at_a_player_first_rechecks_its_creature_slot() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let body = Effect::Seq(vec![
        Effect::LoseLife { who: Selector::Target(0), amount: crabomination::effect::Value::Const(1) },
        Effect::Move {
            what: Selector::TargetFiltered { slot: 1, filter: crabomination::card::SelectionRequirement::Creature },
            to: ZoneDest::Exile,
        },
    ]);
    let life = g.players[1].life;
    cast_then_resolve(&mut g, body, Target::Player(1), vec![Target::Permanent(bear)], |g| {
        g.destroy_permanent(bear, false, &mut Vec::new());
    });
    assert_eq!(g.players[1].life, life - 1, "the legal player slot resolves");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "not exiled from the graveyard");
}

/// CR 608.2b — and when every target is illegal the spell doesn't resolve:
/// the player left the game (CR 800.4a) and the creature died.
#[test]
fn cr_608_2b_a_spell_whose_player_and_creature_targets_are_both_gone_fizzles() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let body = Effect::Seq(vec![
        Effect::LoseLife { who: Selector::Target(0), amount: crabomination::effect::Value::Const(1) },
        Effect::Move {
            what: Selector::TargetFiltered { slot: 1, filter: crabomination::card::SelectionRequirement::Creature },
            to: ZoneDest::Exile,
        },
        Effect::GainLife { who: Selector::You, amount: crabomination::effect::Value::Const(5) },
    ]);
    let life = g.players[0].life;
    cast_then_resolve(&mut g, body, Target::Player(2), vec![Target::Permanent(bear)], |g| {
        g.concede(2);
        g.destroy_permanent(bear, false, &mut Vec::new());
    });
    assert_eq!(g.players[0].life, life, "the spell did not resolve");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear));
}

/// CR 712.6a / 903.9a — a transformed commander that went to exile goes home
/// front face up: Sephiroth, One-Winged Angel reached the command zone still
/// transformed after a mass exile (eight-seat pod, seed 3121014 game 3).
#[test]
fn cr_712_6a_a_transformed_commander_goes_home_front_face_up() {
    let mut g = main_phase();
    let cmd = g.seat_commanders(0, vec![catalog::sephiroth_fabled_soldier()])[0];
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let mut card = g.players[0].command.remove(pos);
    let back = card.definition.back_face.clone().expect("a back face");
    card.front_face = Some(card.definition.arc());
    card.set_definition(std::sync::Arc::new((*back).clone()));
    card.transformed = true;
    g.exile.push(card);
    g.check_state_based_actions();
    let home = g.players[0].command.iter().find(|c| c.id == cmd).expect("home");
    assert!(!home.transformed);
    assert_eq!(home.definition.name, "Sephiroth, Fabled SOLDIER");
}

/// CR 903.9b — "each player shuffles their hand into their library, then
/// draws that many cards": a commander in hand may go to the command zone
/// instead, and "that many" counts what was shuffled in. Molten Psyche put
/// Olivia, Opulent Outlaw into a library (eight-seat pod, seed 3121026 game 17).
#[test]
fn cr_903_9b_a_hand_shuffled_into_a_library_sends_its_commander_home() {
    let mut g = main_phase();
    let cmd = g.seat_commanders(0, vec![catalog::grizzly_bears()])[0];
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let card = g.players[0].command.remove(pos);
    g.players[0].hand.push(card);
    g.add_card_to_hand(0, catalog::forest());
    let hand = g.players[0].hand.len();
    resolve(&mut g, crabomination::card::CardId(0), None, &Effect::ShuffleHandsDrawSame { who: PlayerRef::You });
    assert!(g.players[0].command.iter().any(|c| c.id == cmd), "home");
    assert!(g.players[0].library.iter().all(|c| c.id != cmd));
    assert_eq!(g.players[0].hand.len(), hand - 1, "draws the one card shuffled in");
}

/// CR 712.6a — a transformed permanent exiled "until this leaves" is exiled
/// front face up; only a defeated battle keeps its back face in exile. Aerial
/// Extortionist exiled an Abolisher of Bloodlines as its back face (audit pod
/// seed 3130108 game 5).
#[test]
fn cr_712_6a_a_transformed_permanent_is_exiled_front_face_up() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let dfc = g.add_card_to_battlefield(1, catalog::voldaren_bloodcaster());
    g.transform_permanent(dfc, &mut Vec::new());
    assert!(g.battlefield_find(dfc).unwrap().transformed);
    let exile = Effect::Move {
        what: Selector::TargetFiltered { slot: 0, filter: crabomination::card::SelectionRequirement::Creature },
        to: ZoneDest::Exile,
    };
    resolve(&mut g, src, Some(Target::Permanent(dfc)), &exile);
    let c = g.exile.iter().find(|c| c.id == dfc).expect("exiled");
    assert!(!c.transformed);
    assert_eq!(c.definition.name, "Voldaren Bloodcaster");
}

/// CR 701.40a / 708 — a card that was to be manifested but never reached the
/// battlefield stays where it was, face up: Grafdigger's Cage keeps a Bear in
/// the graveyard against Ghastly Conscription. It used to stay there face
/// down (seven-seat fuzzed audit pod, seed 3141188 game 7).
#[test]
fn cr_701_40a_a_manifest_that_never_entered_leaves_the_card_face_up() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let body = Effect::ManifestFromGraveyard {
        who: PlayerRef::Seat(1),
        filter: crabomination::card::SelectionRequirement::Creature,
    };
    resolve(&mut g, src, None, &body);
    let c = g.players[1].graveyard.iter().find(|c| c.id == bear).expect("kept in the graveyard");
    assert!(!c.face_down);
    assert_eq!(c.definition.name, "Grizzly Bears");
}

/// CR 122.2 — a card that keeps its counters (Skullbriar) still loses them
/// going into a library: Learn from the Past shuffled one in with its +1/+1
/// counter (six-seat census pod, seed 440117 game 13).
#[test]
fn cr_122_2_a_graveyard_shuffled_into_a_library_sheds_kept_counters() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let sb = g.add_card_to_graveyard(1, catalog::skullbriar_the_walking_grave());
    g.players[1].graveyard.iter_mut().find(|c| c.id == sb).unwrap()
        .add_counters(crabomination::card::CounterType::PlusOnePlusOne, 1);
    resolve(&mut g, src, None, &Effect::ShuffleGraveyardIntoLibrary { who: PlayerRef::Seat(1) });
    let c = g.players[1].library.iter().find(|c| c.id == sb).expect("in the library");
    assert!(c.counters.is_empty());
}

/// CR 400.7 — a kicked spell's card in the graveyard is a new object: back in
/// hand and cast again without kicker, Into the Roil doesn't draw. The kicked
/// flag used to ride into the graveyard and read as kicked on the recast (an
/// audit-pod invariant found it on 60+ cards, seed 31731).
#[test]
fn cr_400_7_a_recast_card_is_not_kicked_by_its_last_cast() {
    use crabomination::mana::Color;
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    let roil = g.add_card_to_hand(0, catalog::into_the_roil());
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: roil, target: Some(Target::Permanent(b1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("kicked");
    drain_stack(&mut g);
    let pos = g.players[0].graveyard.iter().position(|c| c.id == roil).expect("in the graveyard");
    assert!(!g.players[0].graveyard[pos].kicked, "the graveyard card is not kicked");
    let card = g.players[0].graveyard.remove(pos);
    g.players[0].hand.push(card);
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: roil, target: Some(Target::Permanent(b2)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("unkicked");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand - 1, "no kicker draw");
}

/// CR 400.7 — a permission stamped on a library card ends when it is drawn.
#[test]
fn cr_400_7_a_drawn_card_loses_its_play_permission() {
    let mut g = main_phase();
    let top = g.add_card_to_library(0, catalog::island());
    let perm = crabomination::card::MayPlayPermission {
        cast_only: false, locks_further_casts: false, one_cast_group: None, player: 0, granted_turn: g.turn_number,
        duration: crabomination::card::MayPlayDuration::EndOfThisTurn, exile_after: false, miracle: false,
        pay_life: false, bottom_after: false, undaunted: false, affinity_for_artifacts: false, enters_tapped: false,
    };
    g.players[0].library.iter_mut().find(|c| c.id == top).unwrap().may_play_until = Some(perm);
    g.draw_one(0, &mut Vec::new());
    let c = g.players[0].hand.iter().find(|c| c.id == top).expect("drawn");
    assert!(c.may_play_until.is_none());
}

/// CR 708 — Missy's "put it onto the battlefield face down as a Cyberman"
/// that never entered (Grafdigger's Cage) leaves the card face up in the
/// graveyard; it sat there face down (fuzzed audit pod, seed 3184380 game 7).
#[test]
fn cr_708_a_cyberman_that_never_entered_stays_face_up() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let body = Effect::PutFaceDownAsCyberman { what: Selector::CardsInZone {
        who: PlayerRef::Seat(1), zone: crabomination::card::Zone::Graveyard,
        filter: crabomination::card::SelectionRequirement::Creature,
    }, tapped: false };
    resolve(&mut g, src, None, &body);
    let c = g.players[1].graveyard.iter().find(|c| c.id == bear).expect("kept in the graveyard");
    assert!(!c.face_down);
    assert_eq!(c.definition.name, "Grizzly Bears");
}

/// CR 400.7 — a graveyard cast permission (Silas Renn's "you may cast that
/// card this turn") doesn't follow the card back to hand.
#[test]
fn cr_400_7_a_graveyard_permission_does_not_follow_a_card_to_hand() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let card = g.add_card_to_graveyard(0, catalog::sol_ring());
    let perm = crabomination::card::MayPlayPermission {
        cast_only: true, locks_further_casts: false, one_cast_group: None, player: 0, granted_turn: g.turn_number,
        duration: crabomination::card::MayPlayDuration::EndOfThisTurn, exile_after: false, miracle: false,
        pay_life: false, bottom_after: false, undaunted: false, affinity_for_artifacts: false, enters_tapped: false,
    };
    g.players[0].graveyard.iter_mut().find(|c| c.id == card).unwrap().may_play_until = Some(perm);
    let back = Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(PlayerRef::You) };
    resolve(&mut g, src, Some(Target::Permanent(card)), &back);
    let c = g.players[0].hand.iter().find(|c| c.id == card).expect("in hand");
    assert!(c.may_play_until.is_none());
}

/// CR 122.2 — a card cast with counters on it (a void counter from exile)
/// is a spell without them; Me, the Immortal-style "keeps its counters" cards
/// aside. (Squee, the Immortal reached the stack with a void counter;
/// fuzzed audit pod, seed 3206648.)
#[test]
fn cr_122_2_a_spell_carries_no_counters_onto_the_stack() {
    use crabomination::mana::Color;
    let mut g = main_phase();
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].hand.iter_mut().find(|c| c.id == bear).unwrap()
        .add_counters(crabomination::card::CounterType::Void, 1);
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    let on_stack = g.stack.iter().find_map(|si| match si {
        crabomination::game::types::StackItem::Spell { card, .. } if card.id == bear => Some(card.counters.is_empty()),
        _ => None,
    });
    assert_eq!(on_stack, Some(true));
}

/// CR 400.7 — a kicked spell countered to the bottom of its owner's library
/// (Spell Crumple) is a new object there: not kicked (audit pod, seed
/// 4200188 game 6).
#[test]
fn cr_400_7_a_spell_countered_into_the_library_forgets_its_kicker() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let thirst = g.add_card_to_hand(0, catalog::bloodchiefs_thirst());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 4);
    g.perform_action(crabomination::game::types::GameAction::CastSpellKicked {
        card_id: thirst,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked Thirst");
    let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let crumple = Effect::CounterSpellToZone {
        what: Selector::Target(0),
        zone: crabomination::effect::CounteredSpellZone::OwnerLibraryBottom,
    };
    resolve(&mut g, src, Some(Target::Permanent(thirst)), &crumple);
    let c = g.players[0].library.iter().find(|c| c.id == thirst).expect("bottomed");
    assert!(!c.kicked);
}

/// CR 701.9a — "you may discard a card. If you do, …" (Pia, Aether Ascetic):
/// the discarding player picks the card, not the engine's highest-mana-value
/// default.
#[test]
fn cr_701_8a_a_may_discard_payoff_discards_the_chosen_card() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = main_phase();
    let ring = g.add_card_to_hand(0, catalog::sol_ring());
    let big = g.add_card_to_hand(0, catalog::serra_angel());
    g.add_card_to_library(0, catalog::glorious_anthem());
    let pia = g.add_card_to_hand(0, catalog::pia_aether_ascetic());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 3);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![ring])]));
    cast(&mut g, pia);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == ring), "the chosen card was discarded");
    assert!(g.players[0].hand.iter().any(|c| c.id == big), "the default pick stayed in hand");
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Glorious Anthem"), "the tutor ran");
}

/// CR 115.1 / 800.4 pods — the slot walker aims a hostile multi-target spell
/// at opponents first for every pod seat, not only one flagged
/// `hostile_player_targets`: the frozen two-player control burned its own
/// face with Crackle with Power at a four-seat table (audit sweep 43001).
#[test]
fn a_pod_seats_crackle_with_power_never_names_its_caster() {
    let mut g = multi_player_game(4);
    g.players[0].hostile_player_targets = false;
    let crackle = catalog::crackle_with_power();
    let (first, rest) = g.auto_targets_for_effect_all_slots_x(&crackle.effect, 0, None, false, None, Some(3));
    let picks: Vec<Target> = first.into_iter().chain(rest).collect();
    assert!(!picks.is_empty());
    assert!(!picks.contains(&Target::Player(0)), "the caster is not a target: {picks:?}");
}

/// CR 603.2 — "at the beginning of each opponent's upkeep" (Fatespinner)
/// never triggers on its controller's own upkeep: a 4-seat pod skipped its
/// own draw step for 70 turns into a no-progress draw (seed 4400248).
#[test]
fn cr_603_2_an_each_opponents_upkeep_trigger_skips_its_controllers_upkeep() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, catalog::fatespinner());
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::Upkeep);
    assert!(g.stack.is_empty(), "not on its controller's upkeep");
    g.active_player_idx = 1;
    g.fire_step_triggers(TurnStep::Upkeep);
    assert_eq!(g.stack.len(), 1, "on an opponent's");
}

/// CR 608.2 — "put any number of them onto the battlefield" (Gishath) and
/// "put up to N lore counters" (a token Saga's) each spend their logged pick
/// once the resolution completes. Both left it behind under a strict fuzzed
/// pod sweep (seed 191001, 3 seats: decks 296,115,359 and 27,359,211,107 for
/// the counter count).
#[test]
fn cr_608_2_a_reveal_pick_and_a_counter_count_spend_their_answers() {
    use crabomination::card::{CardDefinition, CardType, CounterType, SelectionRequirement as R};
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::Value;
    use crabomination::game::types::GameAction;
    // SAFETY: set before any thread reads the environment.
    unsafe { std::env::set_var("CRAB_ANSWER_LOG", "strict") };
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let ox = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let sorcery = |effect: Effect| CardDefinition {
        name: "Gishath's Reveal",
        card_types: vec![CardType::Sorcery],
        effect,
        ..Default::default()
    };
    let mut asked = 0;
    for effect in [
        Effect::RevealTopNPutMatchingToBattlefield { who: PlayerRef::You, count: Value::Const(2), filter: R::Creature, all_tapped: false },
        Effect::AddCountersUpTo {
            what: Selector::ExactObjects(vec![ox]),
            kind: CounterType::PlusOnePlusOne,
            max: Value::Const(1),
            filter: None,
        },
    ] {
        let spell = g.add_card_to_hand(0, sorcery(effect));
        g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        g.resolve_top_of_stack().expect("resolve");
        while let Some(d) = g.pending_decision.as_ref() {
            let answer = match &d.decision {
                Decision::ChooseCards { .. } => DecisionAnswer::Cards(vec![bear]),
                Decision::ChooseAmount { max, .. } => DecisionAnswer::Amount(*max),
                _ => break,
            };
            asked += 1;
            g.submit_decision(answer).expect("answer");
        }
    }
    assert_eq!(asked, 2, "both asks reached the seat");
    assert!(g.battlefield_find(bear).is_some());
    assert_eq!(g.battlefield_find(ox).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

// ── CR 502.3: "doesn't untap during its controller's next untap step" ──────

fn cast_at(g: &mut GameState, id: crabomination::card::CardId, target: Option<Target>) {
    for c in [crabomination::mana::Color::Blue, crabomination::mana::Color::White] {
        g.players[0].mana_pool.add(c, 10);
    }
    g.players[0].mana_pool.add_colorless(10);
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: id,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(g);
}

fn untap_step(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.do_untap();
}

fn tapped(g: &GameState, id: crabomination::card::CardId) -> bool {
    g.battlefield_find(id).expect("on the battlefield").tapped
}

/// CR 502.3 — the rider is one skipped untap and no counter (a stun counter,
/// CR 122.1d, is a different rule): sixteen cards used to fake it with one.
#[test]
fn cr_502_3_frost_titans_hold_skips_one_untap_and_leaves_no_counter() {
    use crabomination::card::CounterType;
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let titan = g.add_card_to_hand(0, catalog::frost_titan());
    cast_at(&mut g, titan, None);
    assert!(tapped(&g, bear));
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::Stun), 0);
    untap_step(&mut g, 1);
    assert!(tapped(&g, bear), "the next untap step is skipped");
    untap_step(&mut g, 1);
    assert!(!tapped(&g, bear), "and only that one");
}

/// CR 502.3 — the skip names *its controller's* untap step: a Seedborn Muse
/// untap during another player's step untaps it and doesn't spend the skip.
#[test]
fn cr_502_3_skip_next_untap_ignores_a_seedborn_untap() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::seedborn_muse());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let breath = g.add_card_to_hand(0, catalog::frost_breath());
    cast_at(&mut g, breath, Some(Target::Permanent(bear)));
    assert!(tapped(&g, bear));
    untap_step(&mut g, 0);
    assert!(!tapped(&g, bear), "seat 0's untap step isn't the bear's controller's");
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    untap_step(&mut g, 1);
    assert!(tapped(&g, bear), "the skip still waits for seat 1's own step");
}

/// CR 903.9b with CR 614.6 — Progenitus "would be put into a graveyard …
/// shuffle it into its owner's library instead": as a commander, the library
/// replacement still lets its owner send it to the command zone. The shuffle
/// bypassed the offer (pod seed 13064056694810588089, the Progenitus seat).
#[test]
fn cr_903_9b_a_commander_shuffled_in_instead_of_dying_goes_home() {
    let mut g = main_phase();
    let id = g.seat_commanders(0, vec![catalog::progenitus()])[0];
    let pos = g.players[0].command.iter().position(|c| c.id == id).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    let mut events = Vec::new();
    g.destroy_permanent(id, false, &mut events);
    assert!(g.players[0].command.iter().any(|c| c.id == id), "home");
    assert!(g.players[0].library.iter().all(|c| c.id != id));
}

/// CR 733.2a / 400.7 — Naru Meha copying a Ghostly Flicker that is still on
/// the stack blinks itself, and its new ETB copies the original again. The
/// copier stops the optional loop (a blink keeps its `CardId` here, so the
/// kept targets never go illegal): the stack drains, the game is live, and
/// the original resolves. (Pod seed 924424; 77002 game 2 ran Naru + Displace
/// to the action cap.)
#[test]
fn cr_733_2a_a_copier_blinking_itself_stops_the_loop() {
    let mut g = main_phase();
    let naru = g.add_card_to_battlefield(0, catalog::naru_meha_master_wizard());
    let island = g.add_card_to_battlefield(0, catalog::island());
    for _ in 0..2 {
        let id = g.add_card_to_hand(0, catalog::ghostly_flicker());
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(2);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(naru)),
            additional_targets: vec![Target::Permanent(island)],
            mode: None,
            x_value: None,
        })
        .expect("cast Ghostly Flicker");
    }
    drain_stack(&mut g);
    assert!(g.game_over.is_none(), "an optional loop is no CR 104.4b draw");
    assert!(g.stack.is_empty());
    assert!(g.battlefield_find(naru).is_some() && g.battlefield_find(island).is_some());
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Ghostly Flicker").count(), 2);
}

/// CR 733.2a — the copier's stop is counted per original: a Dualcaster Mage
/// aimed in turn at each of three Ephemerates on the stack (each copy blinks
/// it into a fresh ETB) made a copy every time, because a single remembered
/// pair reset on each switch (release pod 31836, 7 seats, game 108: Krark +
/// Dualcaster + three Ephemerates to the action cap).
#[test]
fn cr_733_2a_a_copier_alternating_originals_still_stops() {
    let mut g = main_phase();
    let mage = g.add_card_to_battlefield(0, catalog::dualcaster_mage());
    let mut originals = Vec::new();
    for _ in 0..3 {
        let id = g.add_card_to_hand(0, catalog::ephemerate());
        g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(mage)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast Ephemerate");
        originals.push(id);
    }
    let copy = catalog::dualcaster_mage().triggered_abilities[0].effect.clone();
    let before = g.stack.len();
    for round in 0..30 {
        let target = Target::Permanent(originals[round % 3]);
        g.resolve_effect(&copy, &EffectContext::for_ability(mage, 0, Some(target))).expect("copies");
    }
    // `COPIER_REPEATS_PER_TURN` (8) copies per original.
    assert_eq!(g.stack.len() - before, 3 * 8, "each original stops at the cap");
}

/// CR 733.2a / 111.1 — token copiers share the stop: each Naru Meha token a
/// Replication Technique copy made was a new object whose ETB copied the
/// original again (7 seats 32213 game 592: 105,523 actions to the cap). Bug fix.
#[test]
fn cr_733_2a_token_copiers_share_the_stop() {
    let mut g = main_phase();
    let anchor = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::ephemerate());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(anchor)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Ephemerate");
    let copy = catalog::dualcaster_mage().triggered_abilities[0].effect.clone();
    let before = g.stack.len();
    for _ in 0..30 {
        let mut naru = catalog::naru_meha_master_wizard();
        naru.supertypes.clear();
        let token = g.add_card_to_battlefield(0, naru);
        g.battlefield_find_mut(token).unwrap().is_token = true;
        g.resolve_effect(&copy, &EffectContext::for_ability(token, 0, Some(Target::Permanent(id)))).expect("copies");
    }
    assert_eq!(g.stack.len() - before, 8, "thirty token copiers, one cap");
}

/// CR 614.6 / 701.17c — a milled Blightsteel Colossus shuffles back into its
/// owner's hidden library instead, where no effect can find it: Zellix's "mills
/// one or more creature cards" never sees it. (Sweep seed 926094: Zellix +
/// Altar of the Brood re-milled a lone Colossus 400 times into a draw.)
#[test]
fn cr_701_17c_a_mill_shuffled_back_into_the_library_is_not_seen() {
    let mut g = main_phase();
    let zellix = g.add_card_to_battlefield(0, catalog::zellix_sanity_flayer());
    g.add_card_to_library(1, catalog::blightsteel_colossus());
    let before = g.battlefield.len();
    let mill = Effect::Mill { who: Selector::Player(PlayerRef::Seat(1)), amount: crabomination::effect::Value::Const(1) };
    resolve(&mut g, zellix, None, &mill);
    assert_eq!(g.players[1].library.len(), 1, "the Colossus is back in the library");
    assert!(g.players[1].graveyard.is_empty());
    assert_eq!(g.battlefield.len(), before, "no Horror token");
}

/// CR 608.2d — "return a [quality] card from your graveyard" is the resolving
/// player's choice, not the engine's pick: each of these named the cheaper of
/// two legal cards and got it, where the old bodies took the priciest. One row
/// a card: (effect, the player's other answers first, the cheap and pricey
/// cards, where the pick goes).
#[test]
fn cr_608_2d_a_graveyard_return_takes_the_players_pick() {
    use crabomination::card::Zone;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    type Factory = fn() -> crabomination::card::CardDefinition;
    type Row = (&'static str, Effect, Vec<DecisionAnswer>, Factory, Factory, Zone);
    let adventure = |f: Factory| f().adventure.expect("an adventure").effect;
    let rows: Vec<Row> = vec![
        ("Incarnation Technique", catalog::incarnation_technique().effect, vec![], catalog::grizzly_bears, catalog::serra_angel, Zone::Battlefield),
        ("Roots of Wisdom", catalog::roots_of_wisdom().effect, vec![], catalog::forest, catalog::llanowar_elves, Zone::Hand),
        ("Cruel Ultimatum", catalog::cruel_ultimatum().effect, vec![], catalog::grizzly_bears, catalog::serra_angel, Zone::Hand),
        ("Experimental Overload", catalog::experimental_overload().effect, vec![DecisionAnswer::Bool(true)], catalog::lightning_bolt, catalog::divination, Zone::Hand),
        ("Unseal the Necropolis", catalog::unseal_the_necropolis().effect, vec![], catalog::grizzly_bears, catalog::serra_angel, Zone::Hand),
        ("Fetch Quest", adventure(catalog::bramble_familiar), vec![], catalog::grizzly_bears, catalog::serra_angel, Zone::Battlefield),
    ];
    for (name, effect, mut answers, cheap, pricey, zone) in rows {
        let mut g = main_phase();
        // Fetch Quest reads the milled seven: the two go on top.
        let (a, b) = if name == "Fetch Quest" {
            (g.add_card_to_library(0, cheap()), g.add_card_to_library(0, pricey()))
        } else {
            (g.add_card_to_graveyard(0, cheap()), g.add_card_to_graveyard(0, pricey()))
        };
        for seat in 0..2 {
            for _ in 0..8 {
                g.add_card_to_library(seat, catalog::island());
            }
        }
        answers.push(DecisionAnswer::Cards(vec![a]));
        g.decider = Box::new(ScriptedDecider::new(answers));
        let src = g.add_card_to_battlefield(0, catalog::island());
        resolve(&mut g, src, Some(Target::Player(1)), &effect);
        let at = |id| match zone {
            Zone::Battlefield => g.battlefield_find(id).is_some(),
            _ => g.players[0].hand.iter().any(|c| c.id == id),
        };
        assert!(at(a), "{name}: the named card moved");
        assert!(!at(b), "{name}: the priciest stayed");
    }
}

/// CR 702.16b — a permanent with protection from red can't be the target of
/// a red source's ability. The bot's single-slot pick for an activation passes
/// over it for the next legal target instead of offering an activation the
/// engine rejects (the bot then skipped the ability with a legal target left).
#[test]
fn cr_702_16b_the_bots_ability_pick_passes_over_a_protected_target() {
    use crabomination::card::Keyword;
    use crabomination::mana::Color;
    let mut g = main_phase();
    let pyro = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    let mut angel = catalog::serra_angel();
    angel.keywords.push(Keyword::Protection(Color::Red));
    let angel = g.add_card_to_battlefield(1, angel);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // "1 damage to target creature": the Angel is the bigger threat, so the unaware pick.
    let shot = Effect::DealDamage {
        to: Selector::TargetFiltered { slot: 0, filter: crabomination::card::SelectionRequirement::Creature },
        amount: crabomination::effect::Value::Const(1),
    };
    assert_eq!(g.auto_target_for_effect(&shot, 0), Some(Target::Permanent(angel)), "the premise: the unaware pick");
    let picked = g.auto_target_for_ability(&shot, 0, pyro).expect("another target is legal");
    assert_ne!(picked, Target::Permanent(angel));
    assert!(g.check_target_legality(&picked, 0).is_ok() && !g.ability_target_has_protection(&picked, pyro));
}

/// CR 603.2 — the castle lands' "when this land enters untapped" reads how it
/// entered: put onto the battlefield tapped beside three other basics of its
/// type, it does nothing (Mystic Sanctuary, Witch's Cottage and Dwarven Mine
/// re-counted the basics instead); played untapped beside them, it fires.
#[test]
fn cr_603_2_a_castle_land_put_in_tapped_does_not_trigger() {
    use crabomination::card::CardDefinition;
    use crabomination::game::types::GameAction;
    type Factory = fn() -> CardDefinition;
    // (land, its basic, what firing leaves behind: a card on the library top or a new permanent)
    let rows: [(Factory, Factory, bool); 4] = [
        (catalog::mystic_sanctuary, catalog::island, true),
        (catalog::witchs_cottage, catalog::swamp, true),
        (catalog::dwarven_mine, catalog::mountain, false),
        (catalog::gingerbread_cabin, catalog::forest, false),
    ];
    for (land, basic, recurs) in rows {
        for tapped_entry in [true, false] {
            let mut g = main_phase();
            g.decider = Box::new(crabomination::decision::ScriptedDecider::new(vec![
                crabomination::decision::DecisionAnswer::Bool(true),
            ]));
            for _ in 0..3 {
                g.add_card_to_battlefield(0, basic());
            }
            g.add_card_to_library(0, catalog::island());
            // One legal recursion either way: an instant and a creature card.
            g.add_card_to_graveyard(0, catalog::lightning_bolt());
            g.add_card_to_graveyard(0, catalog::grizzly_bears());
            let id = g.add_card_to_hand(0, land());
            let before = g.battlefield.len();
            if tapped_entry {
                let put = Effect::Move {
                    what: Selector::ExactObjects(vec![id]),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                };
                resolve(&mut g, id, None, &put);
            } else {
                g.perform_action(GameAction::PlayLand(id)).expect("land drop");
                drain_stack(&mut g);
            }
            let name = land().name;
            assert_eq!(g.battlefield_find(id).map(|c| c.tapped), Some(tapped_entry), "{name}");
            let fired = if recurs { g.players[0].graveyard.len() == 1 } else { g.battlefield.len() > before + 1 };
            assert_eq!(fired, !tapped_entry, "{name}, entered tapped: {tapped_entry}");
        }
    }
}

/// Regression (4-seat `random_pods` seed 10856, decks 434,1376,5670,5938,
/// game 3: OOM at 13.6 GB): Selvala's "add X mana in any combination of
/// colors" with X off a saturated power pushed one event per pip — two
/// billion of them. The pip count saturates at `SCALE_CEILING`.
#[test]
fn a_saturated_mana_amount_makes_a_bounded_pool() {
    let mut g = main_phase();
    let selvala = g.add_card_to_battlefield(0, catalog::selvala_heart_of_the_wilds());
    let mut huge = catalog::grizzly_bears();
    huge.power = i32::MAX;
    g.add_card_to_battlefield(0, huge);
    let ab = catalog::selvala_heart_of_the_wilds()
        .activated_abilities
        .into_iter()
        .find(|a| a.effect.any_nested(&|e| matches!(e, Effect::AddMana { .. })))
        .expect("the mana ability");
    let events = g.resolve_effect(&ab.effect, &EffectContext::for_ability(selvala, 0, None)).expect("resolves");
    let total = g.players[0].mana_pool.total();
    assert!(total > 0 && total <= 10_000, "{total}");
    assert!(events.len() <= 10_001);
}

/// Regression (7-seat `--pod-random` seed 30520, game 328: a 4.8 GB
/// allocation): Klauth's "mana equal to the total power of attacking creatures"
/// and the other kept-mana adders skipped `mana_pip_count`; under Mana
/// Reflection the multiplier joins the same ceiling.
#[test]
fn a_saturated_kept_mana_amount_makes_a_bounded_pool() {
    let mut g = main_phase();
    let klauth = g.add_card_to_battlefield(0, catalog::klauth_unrivaled_ancient());
    let body = catalog::klauth_unrivaled_ancient().triggered_abilities[0].effect.clone();
    let Effect::AddManaKeptThisTurnAnyColors { who, .. } = body else { panic!("Klauth's attack trigger") };
    let eff = Effect::AddManaKeptThisTurnAnyColors { who, amount: crabomination::effect::Value::Const(i32::MAX) };
    let events = g.resolve_effect(&eff, &EffectContext::for_ability(klauth, 0, None)).expect("resolves");
    let total = g.players[0].mana_pool.restricted_total();
    assert!(total > 0 && total <= 10_000, "{total}");
    assert!(events.len() <= 10_001);
}

/// CR 702.139 — Revolt's "a permanent left the battlefield under your control
/// this turn" sees a bounce through the generic move route (Unsummon), not
/// only the dedicated hand / graveyard / exile funnels; so does the creature
/// count Kutzil's Flanker reads.
#[test]
fn cr_702_139_a_bounce_through_a_move_effect_counts_as_leaving() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let move_home = Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))) };
    g.resolve_effect(&move_home, &EffectContext::for_spell(0, Some(Target::Permanent(bear)), 0, 0)).expect("bounce");
    assert!(g.players[0].hand.iter().any(|c| c.id == bear));
    assert!(g.players[0].permanent_left_battlefield_this_turn);
    assert!(g.players[0].creature_left_battlefield_this_turn);
    assert_eq!(g.players[0].creatures_left_battlefield_count, 1);
}

/// CR 603.7d — a delayed triggered ability's source is the spell that made it:
/// Glimpse of Nature's "whenever you cast a creature spell this turn" records
/// the Glimpse, where a real emblem (CR 114) records none.
#[test]
fn cr_603_7d_a_this_turn_trigger_remembers_its_spell() {
    let mut g = main_phase();
    let glimpse = g.add_card_to_hand(0, catalog::glimpse_of_nature());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    cast(&mut g, glimpse);
    let em = g.players[0].emblems.last().expect("the this-turn trigger");
    assert!(em.this_turn);
    assert_eq!(em.source, Some(glimpse));
}

/// CR 106.1 / 605 — a power-sized "add X mana" is exact however large X is,
/// without one event per mana: Kami of Whispered Hopes at a 54,740-life pod
/// board (seed 26255) pushed millions of `ManaAdded` and ran a process past
/// 6 GB inside a bot probe.
#[test]
fn cr_106_1_a_huge_power_sized_mana_ability_stays_bounded() {
    let mut g = main_phase();
    let kami = g.add_card_to_battlefield(0, catalog::kami_of_whispered_hopes());
    {
        let k = g.battlefield_find_mut(kami).unwrap();
        k.summoning_sick = false;
        k.add_counters(crabomination::card::CounterType::PlusOnePlusOne, 10_000_000);
    }
    let events = g
        .perform_action(crabomination::game::types::GameAction::ActivateAbility {
            card_id: kami,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("tap for mana");
    assert_eq!(g.players[0].mana_pool.total(), 10_000_001);
    assert!(events.len() < 20_000, "{} events", events.len());
}


/// CR 603.10a — a statics-granted "when this is put into a graveyard from the
/// battlefield" (`PermanentDied` / `SelfSource`) looks back in time like a
/// printed one, on a creature and a noncreature artifact alike.
#[test]
fn cr_603_10a_a_granted_put_into_a_graveyard_trigger_fires() {
    use crabomination::card::{
        CardDefinition, CardType, EventKind, EventScope, EventSpec, SelectionRequirement as R, StaticAbility,
        TriggeredAbility,
    };
    use crabomination::effect::{StaticEffect, Value};
    let mut g = main_phase();
    let trig = TriggeredAbility {
        event: EventSpec::new(EventKind::PermanentDied, EventScope::SelfSource),
        effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
    };
    g.add_card_to_battlefield(0, CardDefinition {
        name: "Test Granter",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Your artifacts have \"when this is put into a graveyard, draw a card.\"",
            effect: StaticEffect::GrantTriggeredAbility {
                filter: R::Artifact.and(R::ControlledByYou),
                ability: Box::new(trig),
            },
        }],
        ..Default::default()
    });
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::island());
    }
    let walker = g.add_card_to_battlefield(0, catalog::ornithopter());
    let rock = g.add_card_to_battlefield(0, catalog::sol_ring());
    for (id, what) in [(walker, "artifact creature"), (rock, "noncreature artifact")] {
        let hand = g.players[0].hand.len();
        resolve(&mut g, id, Some(Target::Permanent(id)), &Effect::Destroy { what: Selector::Target(0) });
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), hand + 1, "{what}: the granted trigger drew");
    }
}

/// CR 608.2 — "tap any number …, then [body]" runs its body as the same
/// resolution's tail: a later step still reads what the effect did before
/// the taps (it was a fresh nested resolution that reset `LastMoved`).
#[test]
fn tap_any_number_then_keeps_the_resolutions_scratch() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::Value;
    let mut g = main_phase();
    let top = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let effect = Effect::Seq(vec![
        Effect::Mill { who: Selector::You, amount: Value::ONE },
        Effect::TapAnyNumberThen { filter: R::Creature.and(R::ControlledByYou), body: Box::new(Effect::Noop) },
        Effect::Move { what: Selector::LastMoved, to: ZoneDest::Hand(PlayerRef::You) },
    ]);
    resolve(&mut g, top, None, &effect);
    assert!(g.players[0].hand.iter().any(|c| c.id == top), "the milled card came back");
}

/// CR 601.2c — a cast's later "target" prompt reads the slots already named.
/// Common Goal's optional second biter was offered the first one again, the
/// only answer was refused, and the ask came back (2-seat pod, seed 33170).
#[test]
fn cr_601_2c_a_later_slot_isnt_offered_an_earlier_target() {
    use crabomination::decision::Decision;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    for spare in [false, true] {
        let mut g = main_phase();
        g.players[0].wants_ui = true;
        let foe = g.add_card_to_battlefield(1, catalog::craw_wurm());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let other = spare.then(|| g.add_card_to_battlefield(0, catalog::hill_giant()));
        let spell = g.add_card_to_hand(0, catalog::common_goal());
        g.players[0].mana_pool.add(Color::Green, 2);
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(Target::Permanent(foe)),
            additional_targets: vec![Target::Permanent(bear)],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        let asked = match g.pending_decision.as_ref().map(|d| &d.decision) {
            Some(Decision::ChooseTarget { legal, .. }) => legal.clone(),
            _ => vec![],
        };
        assert_eq!(asked, other.map(Target::Permanent).into_iter().collect::<Vec<_>>(), "spare {spare}");
        assert_eq!(g.stack.is_empty(), spare, "with nobody left to name, the spell is cast");
    }
}

/// CR 107.3a — the X prompt for a hand-paying seat: "creature with mana value
/// X" was named by its target, and Treasure Vault, tapped for its own cost,
/// makes no mana for the X (3-seat pod, seed 33170: X = 1 offered over one
/// Forest, refused, and asked again).
#[test]
fn cr_107_3a_the_x_prompt_offers_only_what_can_be_paid_or_named() {
    use crabomination::decision::Decision;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let activate = |card_id, ability_index, target| GameAction::ActivateAbility {
        card_id,
        ability_index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let plague = g.add_card_to_battlefield(0, catalog::plaguebearer());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Black, 5);
    g.perform_action(activate(plague, 0, Some(Target::Permanent(bear)))).expect("X is 2");
    assert!(g.pending_decision.is_none(), "the target named X");
    g.resolve_top_of_stack().expect("resolves");
    assert!(g.battlefield_find(bear).is_none());
    assert_eq!(g.players[0].mana_pool.total(), 0, "{{2}}{{2}}{{B}} paid");

    let mut g = main_phase();
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let vault = g.add_card_to_battlefield(0, catalog::treasure_vault());
    for forests in 1..=2 {
        g.add_card_to_battlefield(0, catalog::forest());
        let mut h = g.clone();
        h.perform_action(activate(vault, 1, None)).expect("asks");
        let Some(Decision::ChooseAmount { max, .. }) = h.pending_decision.as_ref().map(|d| &d.decision) else {
            panic!("an X prompt")
        };
        assert_eq!(*max, forests / 2, "{forests} Forests");
    }

    // Fiend Artisan asks which creature is sacrificed before its mana is paid: it offered X = 1,023.
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let artisan = g.add_card_to_battlefield(0, catalog::fiend_artisan());
    g.clear_sickness(artisan);
    for def in [catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::forest(), catalog::forest(), catalog::forest()] {
        g.add_card_to_battlefield(0, def);
    }
    g.perform_action(activate(artisan, 0, None)).expect("asks");
    let Some(Decision::ChooseAmount { max, .. }) = g.pending_decision.as_ref().map(|d| &d.decision) else { panic!("an X prompt") };
    assert_eq!(*max, 2, "three Forests, one for the hybrid pip");
}

/// CR 115.3 — one instance of "target" names distinct objects, wherever the
/// effect holds it: behind "unless any player pays {X}" (Soul Strings), beside
/// an untargeted rider (Loaming Shaman), in a chosen mode (Blessed Alliance).
#[test]
fn cr_115_3_a_wrapped_multi_target_instance_names_distinct_objects() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let (a, b) = (g.add_card_to_graveyard(0, catalog::grizzly_bears()), g.add_card_to_graveyard(0, catalog::grizzly_bears()));
    let strings = g.add_card_to_hand(0, catalog::soul_strings());
    g.players[0].mana_pool.add(Color::Black, 3);
    let cast = |second| GameAction::CastSpell {
        card_id: strings,
        target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(second)],
        mode: None,
        x_value: Some(2),
    };
    assert!(matches!(g.perform_action(cast(a)), Err(GameError::DuplicateTarget)));
    g.perform_action(cast(b)).expect("two different cards");

    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let alliance = g.add_card_to_hand(0, catalog::blessed_alliance());
    g.players[0].mana_pool.add(Color::White, 8);
    let cast = |second| GameAction::CastSpellSpree {
        card_id: alliance,
        spree_modes: vec![0, 1],
        target: Some(Target::Player(0)),
        additional_targets: vec![Target::Permanent(bear), Target::Permanent(second)],
        x_value: None,
    };
    assert!(matches!(g.perform_action(cast(bear)), Err(GameError::DuplicateTarget)));
    g.perform_action(cast(other)).expect("two different creatures");

    assert!(catalog::loaming_shaman().triggered_abilities[0].effect.distinct_target_range(None).is_some());
}
