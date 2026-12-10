//! Champions of Kamigawa closure — the last six gap cards and the primitives
//! they added.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::two_player_game;
use crabomination::game::types::Target;
use crabomination::game::*;

/// Cast `def` from hand with the mana pre-floated, then drain the stack.
fn cast(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition, target: Option<Target>) -> CardId {
    let id = g.add_card_to_hand(seat, def);
    g.players[seat].mana_pool.add_colorless(20);
    for c in crabomination::mana::Color::ALL {
        g.players[seat].mana_pool.add(c, 10);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast spell");
    drain_stack(g);
    id
}

/// CR 611.2c — the shroud grant holds while Hisoka's Guard stays tapped and
/// falls off the moment it untaps.
#[test]
fn hisokas_guard_shroud_lasts_while_it_stays_tapped() {
    let mut g = two_player_game();
    let guard = g.add_card_to_battlefield(0, catalog::hisokas_guard());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(guard).unwrap().summoning_sick = false;
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: guard,
        ability_index: 0,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Shroud));

    // Declining the untap keeps the grant alive; untapping ends it.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.do_untap();
    g.check_state_based_actions();
    assert!(g.battlefield_find(guard).unwrap().tapped, "chose not to untap");
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Shroud));

    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    g.do_untap();
    g.check_state_based_actions();
    assert!(!g.battlefield_find(guard).unwrap().tapped);
    assert!(
        !g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Shroud),
        "grant ends with the untap"
    );
}

/// Mindblaze pays out only on an exact count, and shuffles either way.
#[test]
fn mindblaze_burns_only_on_an_exact_guess() {
    for (guess, expect_damage) in [(2u32, true), (3u32, false)] {
        let mut g = two_player_game();
        for _ in 0..2 {
            g.add_card_to_library(1, catalog::grizzly_bears());
        }
        g.add_card_to_library(1, catalog::forest());
        g.decider = Box::new(ScriptedDecider::new([
            DecisionAnswer::NamedCard("Grizzly Bears".to_string()),
            DecisionAnswer::Amount(guess),
        ]));
        cast(&mut g, 0, catalog::mindblaze(), Some(Target::Player(1)));
        assert_eq!(
            g.players[1].life == 12,
            expect_damage,
            "guess {guess}: life {}",
            g.players[1].life
        );
    }
}

/// Moonring Mirror stashes drawn-for cards under itself and swaps the stash
/// for the hand on upkeep.
#[test]
fn moonring_mirror_swaps_its_stash_for_your_hand() {
    let mut g = two_player_game();
    let mirror = g.add_card_to_battlefield(0, catalog::moonring_mirror());
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let mut evs = Vec::new();
    g.draw_one(0, &mut evs);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let stashed = g
        .exile
        .iter()
        .find(|c| c.exiled_with == Some(mirror))
        .map(|c| c.id)
        .expect("the draw exiled the next card under the Mirror");

    let in_hand: Vec<CardId> = g.players[0].hand.iter().map(|c| c.id).collect();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(
        g.players[0].hand.iter().any(|c| c.id == stashed),
        "the stash came back to hand"
    );
    for id in in_hand {
        assert!(g.exile.iter().any(|c| c.id == id), "the old hand went under the Mirror");
    }
}

/// Reweave sacrifices the target and digs to a card sharing one of its types.
#[test]
fn reweave_replaces_the_sacrificed_permanent_with_a_shared_type() {
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(1, catalog::forest());
    let hit = g.add_card_to_library(1, catalog::serra_angel());
    cast(&mut g, 0, catalog::reweave(), Some(Target::Permanent(victim)));
    assert!(g.battlefield_find(victim).is_none(), "target was sacrificed");
    assert!(g.battlefield_find(hit).is_some(), "dug to a creature card");
}

/// Struggle for Sanity bins half the hand: the opponent keeps their picks,
/// the caster's go to the graveyard.
#[test]
fn struggle_for_sanity_splits_the_revealed_hand() {
    let mut g = two_player_game();
    for _ in 0..4 {
        g.add_card_to_hand(1, catalog::grizzly_bears());
    }
    let before = g.players[1].hand.len();
    cast(&mut g, 0, catalog::struggle_for_sanity(), Some(Target::Player(1)));
    assert_eq!(g.players[1].hand.len(), before / 2, "opponent kept their picks");
    assert_eq!(g.players[1].graveyard.len(), before / 2, "the caster's picks were binned");
    assert!(g.exile.is_empty(), "nothing stayed in exile");
}

/// CR 612 — Swirl the Mists rewrites every color word to the chosen one, so a
/// protection-from-white creature ends up with protection from the choice.
#[test]
fn swirl_the_mists_rewrites_protection_color_words() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let knight = g.add_card_to_battlefield(1, catalog::stillmoon_cavalier());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Blue)]));
    cast(&mut g, 0, catalog::swirl_the_mists(), None);
    let kws = g.computed_permanent(knight).unwrap().keywords().to_vec();
    assert!(kws.contains(&Keyword::Protection(Color::Blue)), "white and black → blue");
    assert!(!kws.contains(&Keyword::Protection(Color::White)));
    assert!(!kws.contains(&Keyword::Protection(Color::Black)));
}

/// CR 115.1 — Kemuri-Onna's ETB is "target player discards a card", so it is a
/// target slot and hits *one* player, not every opponent.
///
/// It was `Discard { who: EachOpponent }` with a comment calling that "the only
/// sensible target". It is the pick the bot would make and it is not the same
/// ability: an untargeted discard reaches every opponent at once, and no
/// can't-be-targeted effect stops it.
#[test]
fn kemuri_onna_discards_from_one_targeted_player() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::grizzly_bears());
    }
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::grizzly_bears());
    }
    let p0_before = g.players[0].hand.len();
    let p1_before = g.players[1].hand.len();

    let onna = g.add_card_to_hand(0, catalog::kemuri_onna());
    g.players[0].mana_pool.add_colorless(20);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 20);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: onna,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Kemuri-Onna castable for {4}{B}");
    drain_stack(&mut g);

    // `p0_before` is the three bears; Kemuri-Onna was added after it and left
    // the hand to resolve, so an untouched caster is exactly `p0_before`.
    assert_eq!(g.players[0].hand.len(), p0_before, "the caster discarded nothing");
    assert_eq!(g.players[1].hand.len(), p1_before - 1, "the targeted player discarded one");
}

/// "…that player controls", not "an opponent controls" — the two agree in a
/// heads-up game and diverge the moment there is a third seat.
///
/// Throat Slitter and Mistblade Shinobi both filtered on
/// `ControlledByOpponent`, so a Ninja that connected with seat 1 could destroy
/// or bounce seat 2's creature. The board here has **only** the uninvolved
/// seat's creature, so the old filter finds a legal target and the correct one
/// finds none and resolves targetless.
#[test]
fn ninja_combat_triggers_only_reach_the_damaged_players_board() {
    use crabomination::player::Player;

    /// Local, because each file in this binary has its own; see `tmp.rs`.
    fn advance_to(g: &mut GameState, step: TurnStep) {
        while g.step != step {
            g.perform_action(GameAction::PassPriority).expect("pass priority");
        }
    }

    for (name, def) in [
        ("Throat Slitter", catalog::throat_slitter()),
        ("Mistblade Shinobi", catalog::mistblade_shinobi()),
    ] {
        let mut g = two_player_game();
        g.players.push(Player::new(2, "P2"));
        // The only creature on the board belongs to the seat the Ninja never
        // touches. Grizzly Bears is green, so Throat Slitter's "nonblack"
        // clause does not spare it.
        let bystander = g.add_card_to_battlefield(2, catalog::grizzly_bears());
        let ninja = g.add_card_to_battlefield(0, def);
        g.clear_sickness(ninja);

        advance_to(&mut g, TurnStep::DeclareAttackers);
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: ninja,
            target: AttackTarget::Player(1),
        }]))
        .expect("the Ninja attacks seat 1");
        drain_stack(&mut g);
        advance_to(&mut g, TurnStep::PostCombatMain);

        assert!(
            g.battlefield_find(bystander).is_some(),
            "{name} reached a creature the damaged player does not control",
        );
    }
}

/// CR 700.4 — Samurai of the Pale Curtain exiles a *permanent* that would be
/// put into a graveyard (an opponent's dying creature); a card discarded from
/// hand still reaches the graveyard.
#[test]
fn cr_700_4_samurai_of_the_pale_curtain_exiles_only_permanents() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::samurai_of_the_pale_curtain());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    cast(&mut g, 0, catalog::lightning_bolt(), Some(Target::Permanent(bear)));
    assert!(g.exile.iter().any(|c| c.id == bear), "the dying bear is exiled");
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Lightning Bolt"), "a resolved spell isn't a permanent");
    let card = g.add_card_to_hand(1, catalog::forest());
    let mut events = Vec::new();
    g.discard_card(1, card, &mut events);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == card), "a discard isn't a permanent");
}

/// CR 303.4a — Tallowisp finds only "an Aura card with enchant creature":
/// Spirit Loop (enchant creature you control) and Wild Growth (enchant land)
/// sit above Pacifism and are passed over. Rootwater Shaman's flash covers the
/// same Auras: Pacifism at instant speed, Spirit Loop not.
#[test]
fn cr_303_4a_enchant_creature_is_the_exact_phrase() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tallowisp());
    g.players[0].library.clear();
    let looped = g.add_card_to_library(0, catalog::spirit_loop());
    let growth = g.add_card_to_library(0, catalog::wild_growth());
    let pacifism = g.add_card_to_library(0, catalog::pacifism());
    cast(&mut g, 0, catalog::kami_of_ancient_law(), None);
    let hand: Vec<CardId> = g.players[0].hand.iter().map(|c| c.id).collect();
    assert!(hand.contains(&pacifism), "the enchant-creature Aura is found");
    assert!(!hand.contains(&looped) && !hand.contains(&growth));

    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::rootwater_shaman());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(10);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 5);
    let pac = g.add_card_to_hand(0, catalog::pacifism());
    let lp = g.add_card_to_hand(0, catalog::spirit_loop());
    let cast_at = |card_id, t| GameAction::CastSpell {
        card_id,
        target: Some(Target::Permanent(t)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.would_accept(cast_at(pac, theirs)), "Pacifism has flash");
    assert!(!g.would_accept(cast_at(lp, mine)), "enchant creature you control does not");
}
