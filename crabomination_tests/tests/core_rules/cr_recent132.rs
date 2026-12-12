//! The seventy-third Commander run: CR 118.3 — a "you may pay" mana cost the
//! seat has no way to pay isn't asked. The seventy-fourth: CR 701.20e — a look
//! is no scry; CR 701.6a — a counter to another zone is still a counter.
//! The seventy-fifth: CR 611.2c — "can't block / be blocked / attack this
//! turn" over a group is a rules effect, so later arrivals are bound too; the
//! seventy-ninth: Wakestone Gargoyle, You've Been Caught Stealing, Mark for Death. The
//! eighty-second: CR 608.2h — a leaving permanent's types are last-known, not printed.

use crabomination::catalog;
use crabomination::decision::{DecisionAnswer as A, ScriptedDecider};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::*;
use crabomination::mana::{cost, generic};

/// "You may pay {1}. If you do, draw", then "you may draw". The script's first
/// answer (`false`) goes to whichever ask comes first.
fn pay_then_may_draw() -> Effect {
    let draw = || Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE });
    Effect::Seq(vec![
        Effect::MayPay { description: "Pay {1}?".into(), mana_cost: cost(&[generic(1)]), body: draw(), else_: None },
        Effect::MayDo { description: "Draw?".into(), body: draw() },
    ])
}

fn run(tapped: bool) -> usize {
    run_with(pay_then_may_draw(), 0, tapped)
}

/// Resolves `effect` for seat 0 with one Forest under `forest_seat`, scripted
/// `false` then `true`; returns seat 0's hand size.
fn run_with(effect: Effect, forest_seat: usize, tapped: bool) -> usize {
    let mut g = two_player_game();
    g.players[0].hand.clear();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let forest = g.add_card_to_battlefield(forest_seat, catalog::forest());
    g.battlefield_find_mut(forest).expect("forest").tapped = tapped;
    g.decider = Box::new(ScriptedDecider::new([A::Bool(false), A::Bool(true)]));
    g.resolve_effect(&effect, &EffectContext::for_ability(forest, 0, None)).expect("resolves");
    g.players[0].hand.len()
}

/// CR 118.3 — a player can't pay a cost without the resources to pay it, so
/// a seat with an empty pool and every mana source tapped isn't asked: the
/// `false` reaches the next "may" (an exhausted seat answered one ask per
/// Animation Module trigger — 7,414 asks in pod seed 31202).
#[test]
fn cr_118_3_an_unpayable_may_pay_mana_cost_is_not_asked() {
    assert_eq!(run(true), 0, "no source: the MayDo took the decline");
    assert_eq!(run(false), 1, "an untapped Forest: the MayPay took it");
}

/// CR 118.3 — the rhystic tax ("unless that player pays {1}", Rhystic Study)
/// skips a taxed seat with no way to pay; one with an untapped Forest is asked.
#[test]
fn cr_118_3_an_unpayable_rhystic_tax_is_not_asked() {
    use crabomination::card::WardCost;
    use crabomination::effect::PlayerRef;
    let tax = || {
        Effect::Seq(vec![
            Effect::UnlessPlayerPays {
                who: PlayerRef::EachOpponent,
                cost: WardCost::Mana(cost(&[generic(1)])),
                then: Box::new(Effect::Noop),
                if_paid: None,
            },
            Effect::MayDo {
                description: "Draw?".into(),
                body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
            },
        ])
    };
    assert_eq!(run_with(tax(), 1, true), 0, "the tapped-out opponent wasn't asked");
    assert_eq!(run_with(tax(), 1, false), 1, "the opponent with a Forest was");
}

/// CR 119.4 — a player can pay life only if their life total is at least the
/// payment: at 3 life "you may pay 5 life" isn't asked.
#[test]
fn cr_119_4_a_may_pay_life_the_seat_lacks_is_not_asked() {
    let draw = || Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE });
    let run = |life: i32| {
        let mut g = two_player_game();
        g.players[0].hand.clear();
        g.players[0].life = life;
        for _ in 0..3 {
            g.add_card_to_library(0, catalog::island());
        }
        let effect = Effect::Seq(vec![
            Effect::MayPayLife { description: "Pay 5 life?".into(), amount: Value::Const(5), body: draw(), else_: None },
            Effect::MayDo { description: "Draw?".into(), body: draw() },
        ]);
        g.decider = Box::new(ScriptedDecider::new([A::Bool(false), A::Bool(true)]));
        g.resolve_effect(&effect, &EffectContext::for_ability(crabomination::card::CardId(0), 0, None)).expect("resolves");
        g.players[0].hand.len()
    };
    assert_eq!(run(3), 0, "3 life: the MayDo took the decline");
    assert_eq!(run(20), 1, "20 life: the MayPayLife took it");
}

/// CR 119.4 — Sirocco's "pay 4 life to keep it" per card: at 5 life the
/// second card isn't offered once the first is paid for, so the script's
/// `false` reaches the trailing "may".
#[test]
fn cr_119_4_sirocco_stops_asking_once_the_life_is_spent() {
    use crabomination::card::{CardType, SelectionRequirement as R};
    use crabomination::effect::PlayerRef;
    use crabomination::mana::Color;
    let mut g = two_player_game();
    g.players[0].hand.clear();
    g.players[0].life = 5;
    g.add_card_to_hand(0, catalog::counterspell());
    g.add_card_to_hand(0, catalog::counterspell());
    g.add_card_to_library(0, catalog::island());
    let effect = Effect::Seq(vec![
        Effect::RevealHandDiscardMatchingUnlessPayLife {
            who: PlayerRef::You,
            filter: R::HasColor(Color::Blue).and(R::HasCardType(CardType::Instant)),
            life: 4,
        },
        Effect::MayDo {
            description: "Draw?".into(),
            body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
        },
    ]);
    g.decider = Box::new(ScriptedDecider::new([A::Bool(true), A::Bool(false), A::Bool(true)]));
    g.resolve_effect(&effect, &EffectContext::for_ability(crabomination::card::CardId(0), 0, None)).expect("resolves");
    assert_eq!(g.players[0].life, 1, "one card kept for 4 life");
    assert_eq!(g.players[0].hand.len(), 1, "the other discarded unasked, and the MayDo took the `false`");
}

/// CR 701.20e / 701.20b — "look at the top card of target player's library"
/// shows it to the looker and moves nothing. The look used to pose a scry to
/// the library's owner: Rootwater Mystic let the opponent bottom the card, and
/// the look fired scry triggers.
#[test]
fn cr_701_20e_a_look_at_the_top_is_no_scry() {
    use crabomination::card::seat_bit;
    let mut g = two_player_game();
    let top = g.add_card_to_library(1, catalog::forest());
    g.add_card_to_library(1, catalog::island());
    let mystic = g.add_card_to_battlefield(0, catalog::rootwater_mystic());
    // A scry answer that would bottom the top card, were one asked.
    g.decider = Box::new(ScriptedDecider::new([A::ScryOrder { kept_top: vec![], bottom: vec![top] }]));
    let look = catalog::rootwater_mystic().activated_abilities[0].effect.clone();
    let events = g
        .resolve_effect(&look, &EffectContext::for_ability(mystic, 0, Some(Target::Player(1))))
        .expect("resolves");
    let lib = &g.players[1].library;
    assert_eq!(lib[0].id, top, "the looked-at card stays on top");
    assert!(lib[0].known_to & seat_bit(0) != 0, "the looker knows it");
    assert!(lib[1].known_to & seat_bit(0) == 0, "only the top one");
    assert!(!events.iter().any(|e| matches!(e, GameEvent::ScriedOrSurveiled { .. })), "no scry event");
}

/// CR 701.6a — Memory Lapse counters the spell (it goes on top "instead", a
/// replacement of the graveyard), so "whenever a spell you've cast is
/// countered" hears it: Multani's Presence draws. A counter to another zone
/// (Force of Negation, Memory Lapse — 20 cards) emitted no `SpellCountered`,
/// so Baral and Lullmage Mentor never looted off them either.
#[test]
fn cr_701_6a_a_counter_to_another_zone_is_still_a_counter() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::multanis_presence());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let spell = g.add_card_to_hand(0, catalog::think_twice());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Think Twice");
    let lapse = g.add_card_to_hand(1, catalog::memory_lapse());
    g.players[1].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: lapse, target: Some(Target::Permanent(spell)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Memory Lapse");
    let hand = g.players[0].hand.len();
    drain_stack(&mut g);
    // Lapsed to the top, then the Presence's draw takes it straight back.
    assert_eq!(g.players[0].hand.len(), hand + 1, "Multani's Presence drew off the counter");
    assert!(g.players[0].hand.iter().any(|c| c.id == spell), "the drawn card is the lapsed spell");

    // Spelljack's "exile it instead" (its own arm) counters too.
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Think Twice again");
    let jack = g.add_card_to_hand(1, catalog::spelljack());
    g.players[1].mana_pool.add(Color::Blue, 6);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: jack, target: Some(Target::Permanent(spell)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Spelljack");
    let hand = g.players[0].hand.len();
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == spell), "exiled instead");
    assert_eq!(g.players[0].hand.len(), hand + 1, "Multani's Presence drew off Spelljack");
}

/// Resolves `def`'s activated ability `i` for seat 0 off a fresh copy of it.
fn resolve_ability(g: &mut GameState, def: crabomination::card::CardDefinition, i: usize, target: Option<Target>) {
    let effect = def.activated_abilities[i].effect.clone();
    let src = g.add_card_to_battlefield(0, def);
    g.resolve_effect(&effect, &EffectContext::for_ability(src, 0, target)).expect("resolves");
}

/// CR 611.2c (Tezzeret's Gatebreaker ruling) — "creatures you control can't be
/// blocked this turn" changes no characteristic: a creature that arrives after
/// it resolves can't be blocked either.
#[test]
fn cr_611_2c_a_team_cant_be_blocked_covers_later_creatures() {
    let mut g = two_player_game();
    resolve_ability(&mut g, catalog::tezzerets_gatebreaker(), 0, None);
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(!g.blocker_can_block_attacker(blocker, late), "the later Bear can't be blocked");
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.blocker_can_block_attacker(mine, theirs), "an opponent's creature still can be");
}

/// CR 611.2c (Glaring Spotlight ruling) — "gain hexproof" binds the creatures
/// there as it resolves; "can't be blocked this turn" reaches later ones too.
#[test]
fn cr_611_2c_glaring_spotlight_splits_hexproof_from_unblockable() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let early = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    resolve_ability(&mut g, catalog::glaring_spotlight(), 0, None);
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let kw = |g: &GameState, id| g.computed_permanent(id).unwrap().keywords().contains(&Keyword::Hexproof);
    assert!(kw(&g, early), "the creature there at resolution gains hexproof");
    assert!(!kw(&g, late), "the later one doesn't");
    assert!(!g.blocker_can_block_attacker(blocker, late), "but it can't be blocked");
}

/// CR 611.2c — Headliner Scarlett: "creatures target player controls can't
/// block this turn" binds that player's later creatures too, no one else's.
#[test]
fn cr_611_2c_target_players_creatures_cant_block_includes_later_ones() {
    let mut g = two_player_game();
    let def = catalog::headliner_scarlett();
    let effect = def.triggered_abilities[0].effect.clone();
    let src = g.add_card_to_battlefield(0, def);
    g.resolve_effect(&effect, &EffectContext::for_ability(src, 0, Some(Target::Player(1)))).expect("resolves");
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let late = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(!g.blocker_can_block_attacker(late, attacker), "the target's later creature can't block");
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.blocker_can_block_attacker(mine, theirs), "the caster's creatures still block");
}

/// CR 611.2c — Oriss's "creatures that player controls can't attack this turn"
/// is a lock over that player's creatures, ones that arrive later included.
#[test]
fn cr_611_2c_target_players_creatures_cant_attack_includes_later_ones() {
    let mut g = two_player_game();
    resolve_ability(&mut g, catalog::oriss_samite_guardian(), 1, Some(Target::Player(1)));
    let late = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(late);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    assert!(!g.legal_attackers(1).contains(&late), "the later Bear can't attack");
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(mine);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    assert!(g.legal_attackers(0).contains(&mine), "the caster's creatures still can");
}

/// CR 611.2c — "prevent all damage that would be dealt to creatures [you
/// control] this turn" changes no characteristic: a creature that arrives after
/// the fog resolves is shielded too (Divine Light; Blinding Fog's every seat).
#[test]
fn cr_611_2c_a_creature_fog_shields_later_creatures() {
    for (def, other_seat_too) in [(catalog::divine_light(), false), (catalog::blinding_fog(), true)] {
        let mut g = two_player_game();
        let effect = def.effect.clone();
        let src = g.add_card_to_battlefield(0, def);
        g.resolve_effect(&effect, &EffectContext::for_ability(src, 0, None)).expect("fog resolves");
        let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let bolt = |g: &mut GameState, id| {
            let fx = Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(3) };
            let shock = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            g.resolve_effect(&fx, &EffectContext::for_ability(shock, 1, Some(Target::Permanent(id)))).expect("damage");
        };
        bolt(&mut g, mine);
        bolt(&mut g, theirs);
        drain_stack(&mut g);
        assert!(g.battlefield_find(mine).is_some_and(|c| c.damage == 0), "the later creature is shielded");
        assert_eq!(g.battlefield_find(theirs).is_some(), other_seat_too, "\"creatures\" shields every seat; \"you control\" only yours");
    }
}

/// CR 611.2c — "attacking creatures … gain first strike until end of turn"
/// changes abilities, so it binds the attackers as it resolves (Rally the
/// Forces; the live form couldn't even express "attacking" and granted nothing).
#[test]
fn cr_611_2c_rally_the_forces_arms_the_attackers_it_saw() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.attacking.push(Attack { attacker: bear, target: AttackTarget::Player(1) });
    let def = catalog::rally_the_forces();
    let effect = def.effect.clone();
    let src = g.add_card_to_battlefield(0, def);
    g.resolve_effect(&effect, &EffectContext::for_ability(src, 0, None)).expect("resolves");
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.attacking.push(Attack { attacker: late, target: AttackTarget::Player(1) });
    let fs = |g: &GameState, id| g.computed_permanent(id).unwrap().keywords().contains(&Keyword::FirstStrike);
    assert!(fs(&g, bear), "the attacker gains first strike");
    assert!(!fs(&g, late), "a later attacker doesn't");
}

/// CR 601.2d — an X split "among any number of targets" has no ceiling but X:
/// the bot's Rolling Thunder for X = 10 names ten creatures (the definition's
/// six slots capped it), and each takes its 1.
#[test]
fn cr_601_2d_an_x_divided_split_names_more_than_the_old_slot_cap() {
    let mut g = two_player_game();
    let ids: Vec<_> = (0..10).map(|_| g.add_card_to_battlefield(1, catalog::llanowar_elves())).collect();
    let (first, rest) =
        g.auto_targets_for_effect_all_slots_x(&catalog::rolling_thunder().effect, 0, None, false, None, Some(10));
    assert_eq!(first.iter().count() + rest.len(), 10, "the bot's X = 10 pick names ten");
    let thunder = g.add_card_to_hand(0, catalog::rolling_thunder());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 2);
    g.players[0].mana_pool.add_colorless(11);
    g.perform_action(GameAction::CastSpell {
        card_id: thunder,
        target: Some(Target::Permanent(ids[0])),
        additional_targets: ids[1..].iter().map(|&c| Target::Permanent(c)).collect(),
        mode: None,
        x_value: Some(10),
    })
    .expect("X = 10, ten targets");
    drain_stack(&mut g);
    assert!(ids.iter().all(|&c| g.battlefield_find(c).is_none()), "all ten die");
}

/// CR 601.2d — a divided amount known as targets are chosen caps their count:
/// Ureni's "X damage divided … where X is the number of lands you control"
/// with three lands names three of five creatures, not all five.
#[test]
fn cr_601_2d_a_known_divided_amount_caps_the_target_count() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    for _ in 0..5 {
        g.add_card_to_battlefield(1, catalog::llanowar_elves());
    }
    let def = catalog::ureni_the_song_unending();
    let effect = def.triggered_abilities[0].effect.clone();
    let src = g.add_card_to_battlefield(0, def);
    let (first, rest) = g.auto_targets_for_effect_all_slots_x(&effect, 0, None, false, Some(src), None);
    assert_eq!(first.iter().count() + rest.len(), 3, "three lands, three targets");
}

/// CR 611.2c (Wakestone Gargoyle ruling, 2006-05-01) — "creatures you control
/// with defender can attack this turn" affects defenders that come under your
/// control after it resolves. Bug fix: `legal_attackers` ignored a granted
/// `AttacksAsThoughNoDefender` the declaration honoured.
#[test]
fn cr_611_2c_wakestone_gargoyle_frees_a_later_defender() {
    let mut g = two_player_game();
    resolve_ability(&mut g, catalog::wakestone_gargoyle(), 0, None);
    let late = g.add_card_to_battlefield(0, catalog::wall_of_wood());
    g.clear_sickness(late);
    let theirs = g.add_card_to_battlefield(1, catalog::wall_of_wood());
    g.clear_sickness(theirs);
    g.step = TurnStep::DeclareAttackers;
    assert!(g.legal_attackers(0).contains(&late), "the later Wall may attack");
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    assert!(!g.legal_attackers(1).contains(&theirs), "an opponent's Wall still can't");
}

/// CR 611.2c — You've Been Caught Stealing's "each creature blocks this turn if
/// able" is a requirement, not a characteristic: a later creature is bound too.
#[test]
fn cr_611_2c_caught_stealing_binds_a_later_blocker() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let def = catalog::youve_been_caught_stealing();
    let Effect::ChooseMode(modes) = def.effect.clone() else { panic!("modal") };
    let src = g.add_card_to_battlefield(0, def);
    g.resolve_effect(&modes[0], &EffectContext::for_ability(src, 0, None)).expect("resolves");
    let late = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let kw = g.computed_permanent(late).unwrap().keywords().contains(&Keyword::MustBlock);
    assert!(kw, "a creature arriving after the spell must block too");
}

/// CR 611.2c — Mark for Death's "other creatures that player controls can't
/// block this turn" binds that player's later creatures; the target itself and
/// other players' creatures still block.
#[test]
fn cr_611_2c_mark_for_death_locks_the_targets_teammates_not_the_target() {
    let mut g = two_player_game();
    let marked = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let def = catalog::mark_for_death();
    let effect = def.effect.clone();
    let src = g.add_card_to_battlefield(0, def);
    g.resolve_effect(&effect, &EffectContext::for_ability(src, 0, Some(Target::Permanent(marked)))).expect("resolves");
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let late = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(g.blocker_can_block_attacker(marked, attacker), "the marked creature blocks");
    assert!(!g.blocker_can_block_attacker(late, attacker), "that player's later creature can't");
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs_attacking = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(g.blocker_can_block_attacker(mine, theirs_attacking), "the caster's creatures still block");
}

/// CR 113.10 / 613.1f — a creature that loses all abilities loses a printed
/// "can't attack" too; bug fix: `legal_attackers` pre-filtered on the printed
/// keyword list, so the highlight hid an attacker the declaration accepts.
#[test]
fn cr_613_1f_a_frogged_cant_attack_creature_is_a_legal_attacker() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let mut def = catalog::grizzly_bears();
    def.keywords = vec![Keyword::CantAttack];
    let bear = g.add_card_to_battlefield(0, def);
    g.clear_sickness(bear);
    let frog = catalog::turn_to_frog();
    let fx = frog.effect.clone();
    let src = g.add_card_to_battlefield(0, frog);
    g.resolve_effect(&fx, &EffectContext::for_ability(src, 0, Some(Target::Permanent(bear)))).expect("frog");
    g.step = TurnStep::DeclareAttackers;
    assert!(g.legal_attackers(0).contains(&bear), "the ability is gone, so it may attack");
}

/// Seat 0 with `watcher` and an animated Mutavault (a 2/2 land creature until end of turn).
fn animated_vault(watcher: crabomination::card::CardDefinition) -> (GameState, crabomination::card::CardId) {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, watcher);
    let vault = g.add_card_to_battlefield(0, catalog::mutavault());
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(crabomination::game::types::GameAction::ActivateAbility {
        card_id: vault,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("animate");
    drain_stack(&mut g);
    assert!(g.computed_permanent(vault).unwrap().card_types().contains(&crabomination::card::CardType::Creature), "animated");
    (g, vault)
}

/// CR 700.4 / 608.2h — bug fix (eighty-second): the death funnel's `PermanentDied` read the printed
/// type line, so a dying animated land was no creature to "whenever another creature or artifact
/// you control is put into a graveyard" (Marionette Apprentice) while `CreatureDied` said it was.
#[test]
fn cr_700_4_an_animated_land_dies_as_a_creature_or_artifact() {
    let (mut g, vault) = animated_vault(catalog::marionette_apprentice());
    let life = g.players[1].life;
    let lands = Selector::EachPermanent(crabomination::card::SelectionRequirement::Land);
    let evs = g.resolve_effect(&Effect::Destroy { what: lands }, &EffectContext::for_ability(vault, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == vault), "died");
    assert_eq!(g.players[1].life, life - 1, "Marionette Apprentice heard the land creature die");
}

/// CR 603.6 / 608.2h — the same printed read in the bounce exit: an animated land returned to
/// hand is a creature leaving without dying (Dour Port-Mage draws).
#[test]
fn cr_603_6_an_animated_land_leaves_without_dying_as_a_creature() {
    let (mut g, vault) = animated_vault(catalog::dour_port_mage());
    g.add_card_to_library(0, catalog::island());
    let hand = g.players[0].hand.len();
    let evs = g.remove_from_battlefield_to_hand(vault);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 2, "the Mutavault plus Dour Port-Mage's draw");
}

/// CR 613.1d — bug fix (eighty-second): the entry tallies read the printed type line, so an
/// enchantment entering under Opalescence (a creature as it enters) was no creature to "if a
/// creature entered under your control this turn".
#[test]
fn cr_613_1d_an_enchantment_entering_under_opalescence_entered_as_a_creature() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::opalescence());
    let anthem = g.add_card_to_hand(0, catalog::glorious_anthem());
    g.players[0].creatures_entered_this_turn.clear();
    let dest = crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false };
    let mut evs = Vec::new();
    g.move_card_to(anthem, &dest, &EffectContext::for_ability(anthem, 0, None), &mut evs);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.computed_permanent(anthem).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    assert!(g.players[0].creatures_entered_this_turn.contains(&anthem), "it entered as a creature");
}

/// CR 603.6a — bug fix (eighty-second): a creature spell entering under Ashaya is a Forest land
/// as it enters ("they'll enter the battlefield as lands", 2020-09-25), so landfall triggers. The
/// resolving-spell, token and persist entries emitted no land entry, and the zone-move one read
/// the printed type line.
#[test]
fn cr_603_6a_a_creature_entering_as_a_land_under_ashaya_is_landfall() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::ashaya_soul_of_the_wild());
    g.add_card_to_battlefield(0, catalog::lotus_cobra());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().card_types().contains(&crabomination::card::CardType::Land));
    assert_eq!(g.players[0].mana_pool.total(), 1, "Lotus Cobra's landfall mana");
}

/// CR 613.1d — the move path's entry tallies are taken on the battlefield, by computed types: a
/// creature returned from the graveyard under Ashaya entered as a land (Lotus Cobra's landfall
/// too), not as a nonland permanent.
#[test]
fn cr_613_1d_a_creature_put_onto_the_battlefield_under_ashaya_tallies_as_a_land() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::ashaya_soul_of_the_wild());
    g.add_card_to_battlefield(0, catalog::lotus_cobra());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let (lands, nonland) = (g.players[0].lands_entered_this_turn, g.players[0].nonland_permanents_entered_this_turn);
    let dest = crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false };
    let mut evs = Vec::new();
    g.move_card_to(bear, &dest, &EffectContext::for_ability(bear, 0, None), &mut evs);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].lands_entered_this_turn, lands + 1);
    assert_eq!(g.players[0].nonland_permanents_entered_this_turn, nonland);
    assert!(g.players[0].creatures_entered_this_turn.contains(&bear));
    assert_eq!(g.players[0].mana_pool.total(), 1, "Lotus Cobra's landfall mana");
}

/// CR 613.1d — "an opponent controls more lands than you" (Land Tax, Gift of Estates) counts
/// lands by computed types: an Ashaya board's creatures are Forest lands.
#[test]
fn cr_613_1d_ashayas_creatures_count_as_the_opponents_lands() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(1, catalog::ashaya_soul_of_the_wild());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
    assert!(g.evaluate_predicate(&crabomination::effect::Predicate::OpponentControlsMoreLandsThanYou, &ctx));
}

/// CR 702.14 / 613.1d — legendary landwalk reads the defender's lands by computed types: Ashaya
/// is a legendary creature and, under its own static, a legendary Forest land.
#[test]
fn cr_702_14_legendary_landwalk_sees_ashaya_as_a_legendary_land() {
    let mut g = two_player_game();
    let livonya = g.add_card_to_battlefield(0, catalog::livonya_silone());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(g.blocker_can_block_attacker(bear, livonya), "no legendary land yet");
    g.add_card_to_battlefield(1, catalog::ashaya_soul_of_the_wild());
    assert!(!g.blocker_can_block_attacker(bear, livonya), "Ashaya is a legendary land");
}

/// CR 105.2 / 613.1e — "colors among permanents you control" reads colours now: under a blue
/// Painter's Servant the green Bears are green and blue.
#[test]
fn cr_105_2_colors_among_your_permanents_see_painters_servant() {
    let mut g = two_player_game();
    let servant = g.add_card_to_battlefield(1, catalog::painters_servant());
    g.battlefield_find_mut(servant).unwrap().chosen_color = Some(crabomination::mana::Color::Blue);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_ability(bear, 0, None);
    use crabomination::effect::{Predicate, Value};
    let at_least = |n| Predicate::ValueAtLeast(Value::ColorsAmongYoursAndSpellsCastThisTurn, Value::Const(n));
    assert!(g.evaluate_predicate(&at_least(2), &ctx), "green and blue");
    assert!(!g.evaluate_predicate(&at_least(3), &ctx));
}

/// CR 205.3 — a chosen-type spell discount reads the spell's types with off-battlefield grants:
/// under Maskwood Nexus a Grizzly Bears in hand is every creature type, so Urza's Incubator
/// naming Elf takes {2} off it.
#[test]
fn cr_205_3_maskwood_nexus_spells_take_a_chosen_type_discount() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    let incubator = g.add_card_to_battlefield(0, catalog::urzas_incubator());
    g.battlefield_find_mut(incubator).unwrap().chosen_creature_type = Some(crabomination::card::CreatureType::Elf);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("{1}{G} less {2} is {G}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some());
}
