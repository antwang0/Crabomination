//! Pre-built demo decks shared by the singleplayer client and the TCP server
//! binary; the server skips mulligans, so this also deals 7-card hands.
//!
//! P0 plays **BRG combo** (Cosmogoyf + Thud), P1 **Goryo's Vengeance**
//! reanimator. Many cards are stubs — see `docs/DECK_FEATURES.md`.


use crate::card::CardDefinition;
use crate::catalog::*;
use crate::game::GameState;
use crate::player::Player;

type CardFactory = fn() -> CardDefinition;

/// Build a fresh demo match: two seats, shuffled 60-card decks, 7 cards drawn
/// into each opening hand. `wants_ui` is set on both seats so every decision
/// surfaces as a `pending_decision` for the human/bot to answer.
pub fn build_demo_state() -> GameState {
    use rand::RngExt;
    build_demo_state_seeded(rand::rng().random())
}

/// [`build_demo_state`] with the deal pinned to `seed`, drawn from
/// `GameState.rng` rather than the thread RNG. With
/// `server::bot::set_jitter_seed` on the playing thread, a bot-vs-bot run
/// replays exactly.
pub fn build_demo_state_seeded(seed: u64) -> GameState {
    let mut state = GameState::new(vec![
        Player::new(0, "Player 0"),
        Player::new(1, "Player 1"),
    ]);
    state.rng.reseed(seed);

    let p0_deck: &[CardFactory] = brg_combo_deck();
    let p1_deck: &[CardFactory] = goryos_vengeance_deck();

    for &f in p0_deck { state.add_card_to_library(0, crate::cube::card_arc(f)); }
    state.players[0].library.shuffle(&mut state.rng.draw());
    for &f in p1_deck { state.add_card_to_library(1, crate::cube::card_arc(f)); }
    state.players[1].library.shuffle(&mut state.rng.draw());

    state.players[0].wants_ui = true;
    state.players[1].wants_ui = true;

    state
}

/// 60-card BRG combo deck (Cosmogoyf + Thud + Pact). Player 0's deck.
pub fn brg_combo_deck() -> &'static [CardFactory] {
    &[
        // Lands (25)
        blackcleave_cliffs, blackcleave_cliffs, blackcleave_cliffs, blackcleave_cliffs,
        blightstep_pathway, blightstep_pathway,
        blooming_marsh, blooming_marsh, blooming_marsh, blooming_marsh,
        copperline_gorge, copperline_gorge, copperline_gorge, copperline_gorge,
        darkbore_pathway, darkbore_pathway,
        gemstone_caverns, gemstone_caverns, gemstone_caverns, gemstone_caverns,
        gemstone_mine, gemstone_mine, gemstone_mine, gemstone_mine,
        swamp,
        // Creatures (13)
        callous_sell_sword,
        chancellor_of_the_tangle, chancellor_of_the_tangle, chancellor_of_the_tangle, chancellor_of_the_tangle,
        // Tarmogoyf (graveyard-scaled) — the BRG deck wants the
        // all-graveyards CDA, so the stand-in points at the real Tarmogoyf
        // (Cosmogoyf is now the faithful EOE exile-scaled card).
        tarmogoyf, tarmogoyf, tarmogoyf, tarmogoyf,
        devourer_of_destiny, devourer_of_destiny, devourer_of_destiny, devourer_of_destiny,
        // Spells (22)
        pact_of_negation, pact_of_negation, pact_of_negation, pact_of_negation,
        plunge_into_darkness, plunge_into_darkness, plunge_into_darkness, plunge_into_darkness,
        serum_powder, serum_powder, serum_powder, serum_powder,
        spoils_of_the_vault, spoils_of_the_vault, spoils_of_the_vault, spoils_of_the_vault,
        summoners_pact, summoners_pact,
        thud, thud, thud, thud,
    ]
}

// ── Commander demo ─────────────────────────────────────────────────────────

/// A 4-player Commander free-for-all over [`crate::pod::target_decks`], one
/// per seat (the smoke test's pod). `apply_format` sets 40 life and the
/// 100-card singleton rules; `seat_commanders` places each commander with
/// the CR 903.9b replacement registered.
pub fn build_commander_state() -> GameState {
    use rand::RngExt;
    build_commander_state_seeded(rand::rng().random())
}

/// [`build_commander_state`] with the deal pinned — see
/// [`build_demo_state_seeded`] for why the shuffle moved onto the state's own
/// stream.
pub fn build_commander_state_seeded(seed: u64) -> GameState {
    let decks = crate::pod::pod_field(4);
    deal_pod(crate::pod::build_pod_template(&decks), seed)
}

/// A Commander pod with a player's deck in seat 0 and `opponents` in seats
/// 1.. (2-4 players). The deck is taken as given; validate it first
/// ([`crate::decklist::DecklistParse::commander_list`]). Seeded and dealt as
/// [`build_commander_state_seeded`].
pub fn build_custom_commander_state_seeded(
    commanders: &[CardFactory],
    main: &[CardFactory],
    opponents: &[crate::pod::PodDeck],
    seed: u64,
) -> GameState {
    use crate::pod::SeatDeck;
    let seats: Vec<SeatDeck<'_>> = std::iter::once(SeatDeck { commanders, main })
        .chain(opponents.iter().map(|d| SeatDeck { commanders: d.commanders, main: d.main }))
        .collect();
    deal_pod(crate::pod::build_pod_template_from(&seats), seed)
}

/// A pod of any decks, one per seat, dealt off `seed` — the hosted lobby's
/// builder once a player has submitted their own list.
pub fn build_commander_pod_seeded(
    seats: &[crate::pod::SeatDeck<'_>],
    kind: crate::format::CommanderKind,
    seed: u64,
) -> GameState {
    let mut state = crate::pod::build_pod_template_from(seats);
    if kind != state.commander_kind {
        state.apply_format(kind.format());
    }
    deal_pod(state, seed)
}

/// Pin a pod template's stream to `seed` and shuffle every library off it.
fn deal_pod(mut state: GameState, seed: u64) -> GameState {
    state.rng.reseed(seed);
    for seat in 0..state.players.len() {
        state.players[seat].name = format!("Player {seat}");
        state.players[seat].library.shuffle(&mut state.rng.draw());
    }
    state
}

/// 60-card Goryo's Vengeance reanimator deck. Player 1's deck.
pub fn goryos_vengeance_deck() -> &'static [CardFactory] {
    &[
        // Lands (24)
        cephalid_coliseum,
        flooded_strand, flooded_strand, flooded_strand,
        godless_shrine,
        hallowed_fountain,
        island,
        marsh_flats, marsh_flats, marsh_flats,
        meticulous_archive,
        overgrown_tomb,
        plains,
        polluted_delta, polluted_delta, polluted_delta, polluted_delta,
        shadowy_backstreet,
        swamp,
        undercity_sewers,
        watery_grave,
        // Creatures (17)
        atraxa_grand_unifier, atraxa_grand_unifier, atraxa_grand_unifier, atraxa_grand_unifier,
        griselbrand,
        psychic_frog, psychic_frog, psychic_frog, psychic_frog,
        quantum_riddler, quantum_riddler, quantum_riddler, quantum_riddler,
        solitude, solitude, solitude, solitude,
        // Spells (19)
        ephemerate, ephemerate, ephemerate, ephemerate,
        faithful_mending, faithful_mending, faithful_mending, faithful_mending,
        force_of_negation, force_of_negation, force_of_negation,
        goryos_vengeance, goryos_vengeance, goryos_vengeance, goryos_vengeance,
        prismatic_ending, prismatic_ending, prismatic_ending, prismatic_ending,
        thoughtseize, thoughtseize, thoughtseize,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seeded builders are the deal half of a reproducible bot match —
    /// `server::bot::set_jitter_seed` is the other. Same seed, same order;
    /// a different seed is a different order, so the seed is actually read.
    #[test]
    fn seeded_demo_builders_reproduce_the_deal() {
        let order = |s: &GameState, seat: usize| -> Vec<u32> {
            s.players[seat].library.iter().map(|c| c.id.0).collect()
        };
        for seat in 0..2 {
            assert_eq!(
                order(&build_demo_state_seeded(7), seat),
                order(&build_demo_state_seeded(7), seat),
            );
        }
        assert_ne!(
            order(&build_demo_state_seeded(7), 0),
            order(&build_demo_state_seeded(8), 0),
        );
        for seat in 0..4 {
            assert_eq!(
                order(&build_commander_state_seeded(7), seat),
                order(&build_commander_state_seeded(7), seat),
            );
        }
        assert_ne!(
            order(&build_commander_state_seeded(7), 0),
            order(&build_commander_state_seeded(8), 0),
        );
    }
}
