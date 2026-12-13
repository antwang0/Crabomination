//! CR conformance: 115.7c multi-slot retargeting, 601.2c distinct slots,
//! 707.10 activated-ability copies, and the 104.4b / 732.3 loop guards.

use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{GameAction, Target};
use crabomination::game::*;
use crabomination::mana::Color;

/// CR 115.7c — "choose new targets" repoints *every* declared slot, not just
/// slot 0: Redirect pulls both halves of Snow Day off my creatures.
#[test]
fn cr_115_7c_redirect_repoints_every_slot() {
    let mut g = two_player_game();
    // Draws below would otherwise deck this seat: CR 104.3c/800.4a takes
    // their whole board off the battlefield at the next SBA check.
    crabomination::game::stock_libraries(&mut g, 10);
    let mine_a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mine_b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let snow = g.add_card_to_hand(1, catalog::snow_day());
    g.players[1].mana_pool.add(Color::Blue, 2);
    g.players[1].mana_pool.add_colorless(4);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: snow,
        target: Some(Target::Permanent(mine_a)),
        additional_targets: vec![Target::Permanent(mine_b)],
        mode: None,
        x_value: None,
    })
    .expect("opponent freezes both my creatures");

    let redirect = g.add_card_to_hand(0, catalog::redirect());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: redirect,
        target: Some(Target::Permanent(snow)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Redirect");
    drain_stack(&mut g);

    assert!(!g.battlefield_find(mine_a).unwrap().tapped, "slot 0 moved off my creature");
    assert!(!g.battlefield_find(mine_b).unwrap().tapped, "slot 1 moved off my creature too");
    let theirs_tapped =
        g.battlefield.iter().filter(|c| c.controller == 1 && c.tapped).count();
    // CR 601.2c — the two slots can't name the same object.
    assert_eq!(theirs_tapped, 2, "both slots landed on distinct opposing creatures");
}

/// CR 707.10 — a copied activated ability may choose new targets; the copy
/// takes the scripted pick rather than inheriting the original's.
#[test]
fn cr_706_10_copied_activated_ability_takes_new_targets() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let tim = g.add_card_to_battlefield(0, catalog::prodigal_sorcerer());
    g.clear_sickness(tim);
    let bracers = g.add_card_to_battlefield(0, catalog::illusionists_bracers());
    g.battlefield_find_mut(bracers).unwrap().attached_to = Some(tim);
    let first = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let second = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // The copy's target prompt is the only `ChooseTarget` in flight.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Permanent(
        second,
    ))]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: tim,
        ability_index: 0,
        target: Some(Target::Permanent(first)),
        additional_targets: Vec::new(),
        x_value: None,
        mode: None,
    })
    .expect("ping");
    drain_stack(&mut g);

    assert_eq!(g.battlefield_find(first).unwrap().damage, 1, "the original ping stayed put");
    assert_eq!(g.battlefield_find(second).unwrap().damage, 1, "the copy was re-aimed");
}

/// CR 104.4b — a cost-free activated ability that changes nothing is a
/// mandatory loop the watchdog has to catch; a real cost line is not.
#[test]
fn cr_104_4b_free_activation_is_watched() {
    use crabomination::effect::ActivatedAbility;
    let free = ActivatedAbility { effect: crabomination::effect::Effect::Noop, ..Default::default() };
    assert!(free.is_free(), "{{0}}: with no cost line loops without bound");
    assert!(!ActivatedAbility { tap_cost: true, ..free.clone() }.is_free(), "{{T}} bounds it");
    assert!(!ActivatedAbility { once_per_turn: true, ..free }.is_free(), "a per-turn cap bounds it");
}


/// CR 733.3 — a fragmented loop of free activations is broken by rejecting
/// the repeat, not by drawing the game (that's 732.4's mandatory case).
#[test]
fn cr_733_3_repeated_free_activation_is_rejected() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::effect::{ActivatedAbility, Effect};
    use crabomination::game::types::GameError;
    // "{0}: This creature gains flying" — no cost, no state change.
    let looper = CardDefinition {
        name: "Looper",
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        activated_abilities: vec![ActivatedAbility {
            effect: Effect::GrantKeyword {
                what: crabomination::effect::Selector::This,
                keyword: crabomination::card::Keyword::Flying,
                duration: crabomination::effect::Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let id = g.add_card_to_battlefield(0, looper);
    g.clear_sickness(id);
    let activate = |g: &mut GameState| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        })
    };
    for _ in 0..50 {
        activate(&mut g).expect("under the cap");
        drain_stack(&mut g);
    }
    assert!(
        matches!(activate(&mut g), Err(GameError::LoopMustBeBroken)),
        "the repeat past the cap is refused"
    );
    assert!(g.game_over.is_none(), "a fragmented loop is not a draw");
}

/// CR 733.3 — the same loop **without** resolving between activations, which is
/// the shape a real one takes.
///
/// The test above drains the stack every iteration, so `stack.len()` is 0 at
/// every announcement — and that is the only reason it passed. The watch hashed
/// a fingerprint that *counted the stack*, so an announcement never matched its
/// own previous call and the cap was unreachable in the case it exists for.
/// Two shipped cards reached ~50,000 copies of one ability on one stack in a
/// `--decks cube` game: Blinking Spirit (`{0}`: return this to its owner's hand)
/// and Greater Good, whose sacrifice was spelled in the *effect* and so was paid
/// at resolution, not at announcement — which also means the printed cost
/// cannot be what decides whether to watch.
///
/// ⚠ **Greater Good is no longer one of them, and the case below says why.**
/// Its sacrifice is a real `sac_other_filter` cost since 2026-09-12, so the
/// board bounds it before this watch ever has to: the second announcement has
/// nothing to pay with. The watch is still the backstop for a printed `{0}`
/// that consumes nothing, which is what Blinking Spirit is.
#[test]
fn cr_733_3_repeat_is_rejected_without_resolving_between_activations() {
    use crabomination::game::types::GameError;
    for (name, def, index) in [("Blinking Spirit", catalog::blinking_spirit(), 0usize)] {
        let mut g = two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        // Greater Good's `condition` needs a creature on the board; the Spirit
        // is its own.
        let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(fodder);
        let id = g.add_card_to_battlefield(0, def);
        g.clear_sickness(id);
        let mut refused_at = None;
        for i in 0..200 {
            let r = g.perform_action(GameAction::ActivateAbility {
                card_id: id,
                ability_index: index,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            });
            if matches!(r, Err(GameError::LoopMustBeBroken)) {
                refused_at = Some(i);
                break;
            }
            r.unwrap_or_else(|e| panic!("{name} activation {i}: {e:?}"));
        }
        let at = refused_at.unwrap_or_else(|| panic!("{name} never hit the cap"));
        assert!(at <= 60, "{name} hit the cap at {at}, which is the ~50 the const asks for");
        assert!(g.stack.len() <= 60, "{name} left {} on the stack", g.stack.len());
        assert!(g.game_over.is_none(), "a fragmented loop is not a draw");
    }
}

/// CR 602.5b — and the card the watch above used to need is bounded by its own
/// COST now, one announcement in.
///
/// Greater Good's sacrifice was the effect's first step behind a `condition`
/// that only asked "do you control a creature?" — true until the first copy
/// RESOLVES, so every announcement in between was legal. `abilarms` on
/// `--decks all` seed 23 found the end of it: turn 43, a stack of 3,213 with
/// 3,119 Greater Good activations on it.
#[test]
fn cr_602_5b_greater_goods_sacrifice_is_paid_at_announcement() {
    use crabomination::game::types::GameError;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(fodder);
    let gg = g.add_card_to_battlefield(0, catalog::greater_good());
    g.clear_sickness(gg);
    let activate = |g: &mut crabomination::game::GameState| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: gg,
            ability_index: 0,
            target: None,
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        })
    };
    activate(&mut g).expect("one creature pays for one activation");
    assert!(
        g.players[0].graveyard.iter().any(|c| c.id == fodder),
        "the sacrifice is paid on ANNOUNCEMENT",
    );
    assert!(
        matches!(activate(&mut g), Err(GameError::SelectionRequirementViolated)),
        "the second announcement has nothing to pay with",
    );
    assert_eq!(g.stack.len(), 1, "one activation on the stack, not two");
}

/// CR 733.3 — a paid loop whose cost is met by the source's own mana ability.
/// Basalt Monolith taps for {C}{C}{C} and pays {3} to untap: mana-neutral, so
/// the board is identical at every untap announcement. The mana activation in
/// between used to *reset* the watch, so the untap's key never repeated and an
/// `abilarms` game ran to the 6,000-action cap (`--decks all --seed 773`,
/// 2026-09-09). A mana ability is announced inside the cost it pays (CR
/// 602.2b) and leaves the watch alone.
#[test]
fn cr_733_3_a_paid_loop_through_the_sources_own_mana_ability_is_rejected() {
    use crabomination::game::types::GameError;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let id = g.add_card_to_battlefield(0, catalog::basalt_monolith());
    let activate = |g: &mut GameState, index: usize| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: None,
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        })
    };
    let mut refused_at = None;
    for i in 0..200 {
        activate(&mut g, 0).unwrap_or_else(|e| panic!("tap {i}: {e:?}"));
        assert_eq!(g.players[0].mana_pool.colorless_amount(), 3, "{{C}}{{C}}{{C}} at {i}");
        let r = activate(&mut g, 1);
        if matches!(r, Err(GameError::LoopMustBeBroken)) {
            refused_at = Some(i);
            break;
        }
        r.unwrap_or_else(|e| panic!("untap {i}: {e:?}"));
        drain_stack(&mut g);
        assert!(!g.battlefield_find(id).unwrap().tapped, "untapped again at {i}");
        assert_eq!(g.players[0].mana_pool.colorless_amount(), 0, "the {{3}} spent at {i}");
    }
    let at = refused_at.expect("the Monolith loop never hit the cap");
    assert!((45..=60).contains(&at), "refused at {at}, the ~50 the const asks for");
    assert!(g.game_over.is_none(), "a fragmented loop is not a draw");
}

/// CR 104.4b / 733.4 — a mandatory loop that adds an object every cycle never
/// repeats a board, yet it is still a loop: Secret Arcade makes each Gremlin
/// Tamer token an enchantment, so every token's arrival re-triggers Eerie. The
/// game is a draw long before the board bound, and nobody wins.
#[test]
fn cr_104_4b_a_growing_mandatory_loop_is_a_draw() {
    let mut g = multi_player_game(4);
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let tamer = g.add_card_to_battlefield(0, catalog::gremlin_tamer());
    g.clear_sickness(tamer);
    let arcade = g.add_card_to_hand(0, catalog::secret_arcade_dusty_parlor());
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell { card_id: arcade, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Secret Arcade");
    for _ in 0..20_000 {
        if g.is_game_over() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert!(g.is_game_over(), "the loop ended the game");
    assert_eq!(g.game_over, Some(None), "a draw: no winner");
    assert!(g.battlefield.len() < 1_024, "before the simulators' board bound");
}

/// CR 104.4b — Life and Limb makes each Saproling a Forest, so Sporemound's
/// landfall token re-triggers it: a mandatory loop, a draw before the
/// simulators' board bound (pod 31417, ninety-fifth: ran ~40 s to the cap,
/// the watch reset by the dip under Sapling Nursery's sibling trigger).
#[test]
fn cr_104_4b_life_and_limb_sporemound_is_a_draw() {
    let mut g = multi_player_game(4);
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::life_and_limb());
    g.add_card_to_battlefield(0, catalog::sporemound());
    // Sapling Nursery's Treefolk is no Forest: a terminal sibling resolving
    // above each Sporemound trigger, so the loop dips a level every cycle.
    g.add_card_to_battlefield(0, catalog::sapling_nursery());
    let forest = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(forest)).expect("play Forest");
    for _ in 0..20_000 {
        if g.is_game_over() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!(g.game_over, Some(None), "a draw: no winner");
    assert!(g.battlefield.len() < 1_024, "before the simulators' board bound");
}

/// CR 104.4b — the same growing loop with a non-growing rider in each cycle
/// (Doomwake Giant's constellation shrinks the opponents' creatures) is still
/// a loop: the rider is carried, not a break (pod seed 43039, 6 seats).
#[test]
fn cr_104_4b_a_growing_loop_with_a_rider_is_a_draw() {
    let mut g = multi_player_game(4);
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let tamer = g.add_card_to_battlefield(0, catalog::gremlin_tamer());
    g.clear_sickness(tamer);
    g.add_card_to_battlefield(0, catalog::doomwake_giant());
    let arcade = g.add_card_to_hand(0, catalog::secret_arcade_dusty_parlor());
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell { card_id: arcade, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Secret Arcade");
    for _ in 0..40_000 {
        if g.is_game_over() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!(g.game_over, Some(None), "a draw: no winner");
    assert!(g.battlefield.len() < 1_024, "before the simulators' board bound");
}

/// The growing-loop watch must not draw a finite cascade: creatures dying at
/// once push all their triggers together, and the stack drains from there.
#[test]
fn cr_104_4b_a_finite_trigger_cascade_is_not_a_loop() {
    let mut g = multi_player_game(2);
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::blood_artist());
    for _ in 0..15 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    let wrath = g.add_card_to_hand(0, catalog::wrath_of_god());
    g.players[0].mana_pool.add(Color::White, 4);
    g.perform_action(GameAction::CastSpell { card_id: wrath, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Wrath");
    for _ in 0..2_000 {
        if g.stack.is_empty() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert!(!g.is_game_over(), "a finite cascade is not a draw");
}
