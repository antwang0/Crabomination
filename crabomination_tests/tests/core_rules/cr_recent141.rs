//! The hundred-third Commander run: CR 113.10b / 613.1f — a permanent that
//! lost all abilities has no static abilities left, including the rules-
//! modifying ones read at a funnel rather than through the layers.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{StackItem, Target};
use crabomination::game::*;

/// Turn `victim` into a 1/1 Frog with no abilities (Turn to Frog, seat 1's).
fn frog(g: &mut GameState, victim: CardId) {
    let frog = catalog::turn_to_frog();
    let fx = frog.effect.clone();
    let src = g.add_card_to_battlefield(1, frog);
    g.resolve_effect(&fx, &EffectContext::for_ability(src, 1, Some(Target::Permanent(victim)))).expect("frog");
}

/// One +1/+1 counter on `bear`, put there by seat 0.
fn counter_on(g: &mut GameState, bear: CardId) -> u32 {
    let src = bear;
    g.resolve_effect(
        &Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
        &EffectContext::for_ability(src, 0, Some(Target::Permanent(bear))),
    )
    .expect("counter");
    g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

/// CR 613.1f — a frogged Corpsejack Menace doubles no counters (the doubler
/// table read the printed static).
#[test]
fn cr_613_1f_a_stripped_corpsejack_menace_doubles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let menace = g.add_card_to_battlefield(0, catalog::corpsejack_menace());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        if stripped {
            frog(&mut g, menace);
        }
        assert_eq!(counter_on(&mut g, bear), if stripped { 1 } else { 2 }, "stripped: {stripped}");
    }
}

/// CR 613.1f — the same for a doubler asked through `active_static`
/// (Witherbloom Pestseed's "twice that many of each kind").
#[test]
fn cr_613_1f_a_stripped_counter_doubler_creature_doubles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let seed = g.add_card_to_battlefield(0, catalog::witherbloom_pestseed());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        if stripped {
            frog(&mut g, seed);
        }
        assert_eq!(counter_on(&mut g, bear), if stripped { 1 } else { 2 }, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Melira, Sylvok Outcast no longer stops poison
/// (`player_has_static` read the printed list).
#[test]
fn cr_113_10b_a_stripped_melira_lets_poison_through() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let melira = g.add_card_to_battlefield(0, catalog::melira_sylvok_outcast());
        if stripped {
            frog(&mut g, melira);
        }
        let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.resolve_effect(
            &Effect::AddPoison { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(2) },
            &EffectContext::for_ability(src, 1, None),
        )
        .expect("poison");
        assert_eq!(g.players[0].poison_counters, if stripped { 2 } else { 0 }, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Platinum Angel no longer stops its controller
/// losing at 0 life (the can't-lose funnel read the printed list).
#[test]
fn cr_113_10b_a_stripped_platinum_angel_lets_you_lose() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let angel = g.add_card_to_battlefield(0, catalog::platinum_angel());
        if stripped {
            frog(&mut g, angel);
        }
        g.players[0].life = 0;
        g.check_state_based_actions();
        assert_eq!(g.is_game_over(), stripped, "stripped: {stripped}");
    }
}

/// CR 614.1 + 113.10b — a frogged Kalitas exiles no dying opponent's
/// creature: it goes to the graveyard.
#[test]
fn cr_113_10b_a_stripped_kalitas_exiles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let kalitas = g.add_card_to_battlefield(0, catalog::kalitas_traitor_of_ghet());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        if stripped {
            frog(&mut g, kalitas);
        }
        g.resolve_effect(
            &Effect::Destroy { what: Selector::Target(0) },
            &EffectContext::for_ability(kalitas, 0, Some(Target::Permanent(bear))),
        )
        .expect("destroy");
        assert_eq!(g.players[1].graveyard.iter().any(|c| c.id == bear), stripped, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Grand Abolisher locks no opponent's cast on your
/// turn (the cast-lock walk read the printed list).
#[test]
fn cr_113_10b_a_stripped_grand_abolisher_locks_nothing() {
    use crabomination::game::types::GameAction;
    for stripped in [false, true] {
        let mut g = two_player_game();
        let abolisher = g.add_card_to_battlefield(0, catalog::grand_abolisher());
        if stripped {
            frog(&mut g, abolisher);
        }
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        let r = g.perform_action(GameAction::CastSpell {
            card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
        });
        assert_eq!(r.is_ok(), stripped, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Linvala, Keeper of Silence locks no opponent's
/// creature abilities.
#[test]
fn cr_113_10b_a_stripped_linvala_locks_nothing() {
    use crabomination::game::types::GameAction;
    for stripped in [false, true] {
        let mut g = two_player_game();
        let linvala = g.add_card_to_battlefield(0, catalog::linvala_keeper_of_silence());
        if stripped {
            frog(&mut g, linvala);
        }
        let elf = g.add_card_to_battlefield(1, catalog::llanowar_elves());
        g.clear_sickness(elf);
        g.priority.player_with_priority = 1;
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: elf, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        });
        assert_eq!(r.is_ok(), stripped, "stripped: {stripped}");
    }
}

/// Seat 1's Lightning Bolt at seat 0's `plain` bear, with seat 0's hexproof
/// bear beside it; seat 0's script answers every target ask with the hexproof
/// bear. Returns (state, bolt, hexproof bear).
fn bolt_beside_hexproof_bear() -> (GameState, CardId, CardId) {
    use crabomination::card::Keyword;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::GameAction;
    let mut g = two_player_game();
    let plain = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut def = catalog::grizzly_bears();
    def.keywords.push(Keyword::Hexproof);
    let warded = g.add_card_to_battlefield(0, def);
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(plain)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt");
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Permanent(warded))]));
    (g, bolt, warded)
}

fn bolt_target(g: &GameState, bolt: CardId) -> Option<Target> {
    g.stack.iter().find_map(|s| match s {
        StackItem::Spell { card, target, .. } if card.id == bolt => target.clone(),
        _ => None,
    })
}

/// CR 115.7 + 702.11b — Misdirection can't move an opponent's Bolt onto the
/// chooser's own hexproof creature: the new target must be legal for the
/// *spell's* controller. The retarget walk asked the chooser.
#[test]
fn cr_115_7_misdirection_cant_aim_an_opponents_spell_at_your_hexproof_creature() {
    let (mut g, bolt, warded) = bolt_beside_hexproof_bear();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.resolve_effect(
        &Effect::ChangeSpellTarget { what: Selector::Target(0) },
        &EffectContext::for_ability(src, 0, Some(Target::Permanent(bolt))),
    )
    .expect("misdirect");
    assert_ne!(bolt_target(&g, bolt), Some(Target::Permanent(warded)));
}

/// CR 115.7d — the same through Redirect's "choose new targets" walk.
#[test]
fn cr_115_7d_redirect_cant_aim_an_opponents_spell_at_your_hexproof_creature() {
    let (mut g, bolt, warded) = bolt_beside_hexproof_bear();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.resolve_effect(
        &Effect::ChooseNewTargetsForSpell { what: Selector::Target(0) },
        &EffectContext::for_ability(src, 0, Some(Target::Permanent(bolt))),
    )
    .expect("redirect");
    assert_ne!(bolt_target(&g, bolt), Some(Target::Permanent(warded)));
}

/// Activate `walker`'s loyalty ability `idx` for seat 0 (its main phase).
fn activate_loyalty(g: &mut GameState, walker: CardId, idx: usize) -> bool {
    use crabomination::game::types::GameAction;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: walker, ability_index: idx, target: None, x_value: None })
        .is_ok()
}

/// CR 113.10b / 606.3 — loyalty abilities are activated abilities: Gideon
/// Blackblade, a creature on its controller's turn, has none under Humility
/// (`effective_loyalty_abilities` read the printed list).
#[test]
fn cr_113_10b_a_stripped_planeswalker_activates_no_loyalty_ability() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let gideon = g.add_card_to_battlefield(0, catalog::gideon_blackblade());
        if stripped {
            g.add_card_to_battlefield(1, catalog::humility());
        }
        assert_eq!(activate_loyalty(&mut g, gideon, 0), !stripped, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Kasmina, Enigma Sage shares no loyalty abilities:
/// Gideon's index past its two printed ones (Kasmina's +2) is gone.
#[test]
fn cr_113_10b_a_stripped_kasmina_shares_no_loyalty_ability() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let kasmina = g.add_card_to_battlefield(0, catalog::kasmina_enigma_sage());
        let gideon = g.add_card_to_battlefield(0, catalog::gideon_blackblade());
        if stripped {
            frog(&mut g, kasmina);
        }
        assert_eq!(activate_loyalty(&mut g, gideon, 2), !stripped, "stripped: {stripped}");
    }
}

/// CR 113.10b / 614.12 — a dying permanent's own death replacement is read off
/// its snapshot; a frogged Firestorm Phoenix / Gravebane Zombie dies normally.
#[test]
fn cr_113_10b_a_stripped_permanent_keeps_no_self_death_replacement() {
    for (name, def) in [("phoenix", catalog::firestorm_phoenix as fn() -> _), ("zombie", catalog::gravebane_zombie)] {
        for stripped in [false, true] {
            let mut g = two_player_game();
            let it = g.add_card_to_battlefield(0, def());
            if stripped {
                frog(&mut g, it);
            }
            let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            g.resolve_effect(
                &Effect::Destroy { what: Selector::Target(0) },
                &EffectContext::for_ability(src, 1, Some(Target::Permanent(it))),
            )
            .expect("destroy");
            assert_eq!(g.players[0].graveyard.iter().any(|c| c.id == it), stripped, "{name} stripped: {stripped}");
        }
    }
}

/// CR 113.10b — Nicol Bolas, Dragon-God has the loyalty abilities of each
/// other planeswalker; a frogged Gideon Blackblade has none to lend.
#[test]
fn cr_113_10b_dragon_god_borrows_nothing_from_a_stripped_planeswalker() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let bolas = g.add_card_to_battlefield(0, catalog::nicol_bolas_dragon_god());
        let gideon = g.add_card_to_battlefield(1, catalog::gideon_blackblade());
        if stripped {
            frog(&mut g, gideon);
        }
        let printed = catalog::nicol_bolas_dragon_god().loyalty_abilities.len();
        assert_eq!(activate_loyalty(&mut g, bolas, printed), !stripped, "stripped: {stripped}");
    }
}

/// A named card with a probe of the board after it died.
type FlagCase = (&'static str, fn() -> crabomination::card::CardDefinition, fn(&GameState) -> bool);

/// CR 113.10b / 614 — the printed self-replacement *flags* go with the
/// abilities: a frogged Darksteel Colossus stays in the graveyard, a frogged
/// Gloomshrieker isn't exiled, a frogged Nissa's Chosen isn't bottomed.
#[test]
fn cr_113_10b_a_stripped_permanent_keeps_no_self_replacement_flag() {
    let cases: [FlagCase; 3] = [
        ("colossus", catalog::darksteel_colossus, |g| g.players[0].library.is_empty()),
        ("gloomshrieker", catalog::gloomshrieker, |g| g.exile.is_empty()),
        ("nissa's chosen", catalog::nissas_chosen, |g| g.players[0].library.is_empty()),
    ];
    for (name, def, replaced_nowhere) in cases {
        for stripped in [false, true] {
            let mut g = two_player_game();
            g.players[0].library.clear();
            let it = g.add_card_to_battlefield(0, def());
            if stripped {
                frog(&mut g, it);
            }
            g.remove_from_battlefield_to_graveyard_raw(it);
            let in_yard = g.players[0].graveyard.iter().any(|c| c.id == it);
            assert_eq!(in_yard, stripped, "{name} stripped: {stripped}");
            assert_eq!(replaced_nowhere(&g), stripped, "{name} stripped: {stripped}");
        }
    }
}

/// CR 702.69a / 614.6 — Gravestorm counts permanents *put into* a graveyard
/// from the battlefield: not a Legacy Weapon its own replacement shuffles
/// back, nor a Sol Ring Rest in Peace exiles. (Disciple of the Vault's
/// `PermanentDied` already skipped both; the turn's tally did not.)
#[test]
fn cr_702_69a_a_replaced_graveyard_trip_is_not_counted() {
    use crabomination::card::SelectionRequirement;
    for (name, def, rip, counted) in [
        ("sol ring", catalog::sol_ring as fn() -> crabomination::card::CardDefinition, false, true),
        ("sol ring under rest in peace", catalog::sol_ring, true, false),
        ("legacy weapon", catalog::legacy_weapon, false, false),
    ] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::disciple_of_the_vault());
        if rip {
            g.add_card_to_battlefield(1, catalog::rest_in_peace());
        }
        g.add_card_to_battlefield(0, def());
        let ctx = EffectContext::for_ability(CardId(0), 0, None);
        let evs = g
            .resolve_effect(
                &Effect::Sacrifice { who: Selector::You, count: Value::Const(1), filter: SelectionRequirement::Artifact },
                &ctx,
            )
            .unwrap();
        g.dispatch_triggers_for_events(&evs);
        let triggered = g.stack.iter().any(|s| matches!(s, StackItem::Trigger { .. }));
        assert_eq!(triggered, counted, "{name}: Disciple");
        assert_eq!(g.permanents_to_graveyard_this_turn, u32::from(counted), "{name}: gravestorm");
    }
}

/// CR 113.10b / 614 — Kumano's Pupils' "a creature dealt damage this turn by
/// it would die, exile it instead" goes with its abilities: a frogged Pupils'
/// victim dies.
#[test]
fn cr_113_10b_a_stripped_kumanos_pupils_exiles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let pupils = g.add_card_to_battlefield(0, catalog::kumanos_pupils());
        if stripped {
            frog(&mut g, pupils);
        }
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.resolve_effect(
            &Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(2) },
            &EffectContext::for_ability(pupils, 0, Some(Target::Permanent(bear))),
        )
        .expect("damage");
        g.check_state_based_actions();
        assert!(g.battlefield_find(bear).is_none(), "stripped: {stripped}");
        assert_eq!(g.players[1].graveyard.iter().any(|c| c.id == bear), stripped, "stripped: {stripped}");
    }
}

/// CR 113.10b / 603.8 — a state trigger is an ability: a frogged Dandân
/// (no Islands) and a frogged, lonely Emperor Crocodile stay.
#[test]
fn cr_113_10b_a_stripped_permanent_has_no_state_trigger() {
    for (name, def) in [("dandan", catalog::dandan as fn() -> crabomination::card::CardDefinition), ("crocodile", catalog::emperor_crocodile)] {
        for stripped in [false, true] {
            let mut g = two_player_game();
            let it = g.add_card_to_battlefield(0, def());
            if stripped {
                frog(&mut g, it);
            }
            g.check_state_based_actions();
            for _ in 0..4 {
                if matches!(g.stack.last(), Some(StackItem::Trigger { .. })) {
                    let _ = g.resolve_top_of_stack();
                }
            }
            assert_eq!(g.battlefield_find(it).is_some(), stripped, "{name} stripped: {stripped}");
        }
    }
}

/// CR 305.7 / 603.8 — under Blood Moon Dark Depths is a Mountain with no
/// abilities: emptied of ice counters, it makes no Marit Lage.
#[test]
fn cr_305_7_dark_depths_under_blood_moon_has_no_state_trigger() {
    for moon in [false, true] {
        let mut g = two_player_game();
        if moon {
            g.add_card_to_battlefield(1, catalog::blood_moon());
        }
        let depths = g.add_card_to_battlefield(0, catalog::dark_depths());
        if let Some(c) = g.battlefield_find_mut(depths) {
            c.counters.clear();
        }
        g.check_state_based_actions();
        for _ in 0..4 {
            if matches!(g.stack.last(), Some(StackItem::Trigger { .. })) {
                let _ = g.resolve_top_of_stack();
            }
        }
        assert_eq!(g.battlefield_find(depths).is_some(), moon, "moon: {moon}");
    }
}

/// CR 113.10b / 702.79a / 702.93a — persist and undying are abilities of the
/// dying permanent: a frogged Kitchen Finks / Young Wolf stays dead.
#[test]
fn cr_113_10b_a_stripped_persist_or_undying_creature_stays_dead() {
    for (name, def) in [("finks", catalog::kitchen_finks as fn() -> _), ("wolf", catalog::young_wolf)] {
        for stripped in [false, true] {
            let mut g = two_player_game();
            let it = g.add_card_to_battlefield(0, def());
            if stripped {
                frog(&mut g, it);
            }
            let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            g.resolve_effect(
                &Effect::Destroy { what: Selector::Target(0) },
                &EffectContext::for_ability(src, 1, Some(Target::Permanent(it))),
            )
            .expect("destroy");
            drain_stack(&mut g);
            let back = g.battlefield.iter().any(|c| c.definition.name == def().name);
            assert_eq!(back, !stripped, "{name} stripped: {stripped}");
        }
    }
}
