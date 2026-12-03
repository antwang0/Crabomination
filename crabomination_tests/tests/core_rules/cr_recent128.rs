//! CR 601.2g / 107.4e — proper tapping for a hand-paying seat (`manual_mana`)
//! when the cost has hybrid pips.
//!
//! Bug (client report, 2026-12-01: "some cases with hybrid mana where it
//! doesn't auto tap even though there is only one way to pay"): any cost with
//! a `{W/B}`, `{2/R}` or `{C/W}` pip skipped the source-choice analysis and
//! bounced `ManualTapRequired` whenever an untapped source could have
//! helped — Orzhov Guildmage over exactly a Plains and a Swamp asked the
//! player to tap both by hand, and a hybrid spell nothing could pay was
//! posed as "tap mana" instead of refused. A cast now stops only when two
//! payments would tap different sources.

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::game::*;

/// A hand-paying seat with `lands` untapped and `spell` in hand.
fn board(spell: fn() -> CardDefinition, lands: &[fn() -> CardDefinition]) -> (GameState, CardId, Vec<CardId>) {
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let lands: Vec<CardId> = lands.iter().map(|l| g.add_card_to_battlefield(0, l())).collect();
    for c in g.battlefield.iter_mut() {
        c.tapped = false;
    }
    let id = g.add_card_to_hand(0, spell());
    (g, id, lands)
}

fn cast(g: &mut GameState, id: CardId) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
}

fn is_tapped(g: &GameState, id: CardId) -> bool {
    g.battlefield.iter().find(|c| c.id == id).is_some_and(|c| c.tapped)
}

/// Boards with exactly one set of sources that pays: the cast goes through
/// and taps that set (`true` = must tap; `false` = must stay untapped).
#[test]
fn a_hybrid_cost_with_one_payment_auto_taps() {
    use catalog::{
        essenceknit_scholar, forest, island, kitchen_finks, mountain, orzhov_guildmage, plains, savannah,
        scrubland, spectral_procession, swamp, ulalek_fused_atrocity,
    };
    type Case = (&'static str, fn() -> CardDefinition, Vec<(fn() -> CardDefinition, bool)>);
    let cases: Vec<Case> = vec![
        // The report: {W/B}{W/B}, one of each.
        ("{W/B}{W/B} off Plains + Swamp", orzhov_guildmage, vec![(plains, true), (swamp, true)]),
        ("{W/B}{W/B} off two Plains", orzhov_guildmage, vec![(plains, true), (plains, true)]),
        // A dual that could pay either half: both payments tap the same two.
        ("{W/B}{W/B} off Scrubland + Plains", orzhov_guildmage, vec![(scrubland, true), (plains, true)]),
        // An off-colour source can't help, so holding it back is no choice.
        (
            "{W/B}{W/B} beside a Mountain",
            orzhov_guildmage,
            vec![(plains, true), (swamp, true), (mountain, false)],
        ),
        ("{1}{G/W}{G/W} off Forest, Forest, Plains", kitchen_finks, vec![(forest, true), (forest, true), (plains, true)]),
        (
            "{1}{G/W}{G/W} off Savannah, Forest, Plains",
            kitchen_finks,
            vec![(savannah, true), (forest, true), (plains, true)],
        ),
        // {B}{B/G}{G}: the fixed pips pin the Swamp and one Forest, the
        // hybrid takes the other Forest.
        ("{B}{B/G}{G} off Swamp + two Forests", essenceknit_scholar, vec![(swamp, true), (forest, true), (forest, true)]),
        // {2/W} x3: all white, all generic, and the one mix that fits.
        ("{2/W}x3 off three Plains", spectral_procession, vec![(plains, true), (plains, true), (plains, true)]),
        ("{2/W}x3 off six Forests", spectral_procession, vec![(forest, true); 6]),
        (
            "{2/W}x3 off Plains + four Forests",
            spectral_procession,
            vec![(plains, true), (forest, true), (forest, true), (forest, true), (forest, true)],
        ),
        // {C/W}{C/U}{C/B}{C/R}{C/G} with no colorless source: one basic each.
        (
            "{C/x}x5 off the five basics",
            ulalek_fused_atrocity,
            vec![(plains, true), (island, true), (swamp, true), (mountain, true), (forest, true)],
        ),
    ];
    for (label, spell, lands) in cases {
        let defs: Vec<fn() -> CardDefinition> = lands.iter().map(|(l, _)| *l).collect();
        let (mut g, id, ids) = board(spell, &defs);
        let r = cast(&mut g, id);
        assert!(r.is_ok(), "{label}: one payment exists, so it auto-taps; got {r:?}");
        assert!(!g.players[0].hand.iter().any(|c| c.id == id), "{label}: the spell left the hand");
        for ((_, must_tap), land) in lands.iter().zip(&ids) {
            assert_eq!(is_tapped(&g, *land), *must_tap, "{label}: land {land:?} tapped state");
        }
        assert_eq!(g.players[0].mana_pool.total(), 0, "{label}: nothing left floating");
    }
}

/// Boards where two payments tap different sources still stop for the
/// player, and nothing is tapped on their behalf.
#[test]
fn a_hybrid_cost_with_a_real_choice_still_asks() {
    use catalog::{forest, island, kitchen_finks, orzhov_guildmage, plains, spectral_procession, swamp};
    type Case = (&'static str, fn() -> CardDefinition, Vec<fn() -> CardDefinition>);
    let cases: Vec<Case> = vec![
        // Keep the Plains up, or a Swamp?
        ("{W/B}{W/B} off Plains, Swamp, Swamp", orzhov_guildmage, vec![plains, swamp, swamp]),
        // The generic can hold back a Forest or the Island.
        ("{1}{G/W}{G/W} with a spare Island", kitchen_finks, vec![forest, forest, plains, island]),
        // Three Plains for WWW, or two Plains + any two for W W {2}.
        ("{2/W}x3 off three Plains + a Forest", spectral_procession, vec![plains, plains, plains, forest]),
    ];
    for (label, spell, lands) in cases {
        let (mut g, id, ids) = board(spell, &lands);
        let r = cast(&mut g, id);
        assert!(matches!(r, Err(GameError::ManualTapRequired { .. })), "{label}: a real choice; got {r:?}");
        assert!(g.players[0].hand.iter().any(|c| c.id == id), "{label}: the spell stays in hand");
        assert!(ids.iter().all(|l| !is_tapped(&g, *l)), "{label}: no source tapped for the player");
    }
}

/// A hybrid cost nothing on the board can pay is a refusal, not a "tap mana"
/// prompt: the old check asked only whether any relevant source was
/// untapped, so the client armed a cast that could never complete and the
/// castable border lit a spell the player could not cast.
#[test]
fn an_unpayable_hybrid_cost_is_refused_not_posed_as_a_manual_tap() {
    use catalog::{forest, mountain, orzhov_guildmage, plains, spectral_procession};
    for (label, spell, lands) in [
        ("{W/B}{W/B} off Plains + Mountain", orzhov_guildmage as fn() -> CardDefinition, vec![plains, mountain]),
        ("{2/W}x3 off Plains + Forest", spectral_procession, vec![plains, forest]),
    ] {
        let lands: Vec<fn() -> CardDefinition> = lands;
        let (mut g, id, ids) = board(spell, &lands);
        let r = cast(&mut g, id);
        assert!(
            r.as_ref().is_err_and(|e| !matches!(e, GameError::ManualTapRequired { .. })),
            "{label}: unpayable, so refused; got {r:?}",
        );
        assert!(g.players[0].hand.iter().any(|c| c.id == id), "{label}: the spell stays in hand");
        assert!(ids.iter().all(|l| !is_tapped(&g, *l)), "{label}: the failed payment rolled back");
        g.priority.player_with_priority = 0;
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        assert!(!g.castable_hand_cards(0).contains(&id), "{label}: not castable");
    }
}

/// The manual-tap flow on a hybrid cost: the player taps one source, the
/// re-submitted cast (what the client's pending-cast driver fires on every
/// tap) finds one way left to pay the rest and finishes on its own.
#[test]
fn a_partial_manual_tap_on_a_hybrid_cost_completes_once_forced() {
    use catalog::{orzhov_guildmage, plains, swamp};
    let (mut g, id, ids) = board(orzhov_guildmage, &[plains, swamp, swamp]);
    assert!(matches!(cast(&mut g, id), Err(GameError::ManualTapRequired { .. })));
    // The player spends the Plains: {W} floats, and the two Swamps left are
    // interchangeable for the other {W/B}.
    g.perform_action(GameAction::ActivateAbility {
        card_id: ids[0],
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap the Plains");
    cast(&mut g, id).expect("{W} floating + either Swamp pays {W/B}{W/B}");
    assert!(!g.players[0].hand.iter().any(|c| c.id == id), "the cast went through");
    assert_eq!(ids[1..].iter().filter(|l| is_tapped(&g, **l)).count(), 1, "exactly one Swamp tapped");
    assert_eq!(g.players[0].mana_pool.total(), 0, "the floating {{W}} was spent");
}

/// The same flow where what the player tapped leaves a real choice: {B}
/// floating, and the other {W/B} can come from the Plains or a Swamp.
#[test]
fn a_partial_manual_tap_that_leaves_a_choice_still_asks() {
    use catalog::{orzhov_guildmage, plains, swamp};
    let (mut g, id, ids) = board(orzhov_guildmage, &[plains, swamp, swamp]);
    g.perform_action(GameAction::ActivateAbility {
        card_id: ids[1],
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap a Swamp");
    assert!(matches!(cast(&mut g, id), Err(GameError::ManualTapRequired { .. })));
    assert!(!is_tapped(&g, ids[0]) && !is_tapped(&g, ids[2]), "neither candidate tapped");
}
