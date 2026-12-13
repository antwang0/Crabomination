//! What a seat knows of the hidden zones, and a redeal that keeps it.
//!
//! Step 1 of the hidden-distribution model (ML_NOTES "The hidden
//! distribution model"). Every redeal in the program
//! ([`determinize_hidden`](super::bot::determinize_hidden), the round-39
//! belief redeal, [`honest::redeal`](super::honest::redeal)) used to treat
//! every card in a hand or library as unseen. That forgets what the seat
//! saw: a card bounced to its owner's hand, a hand Duress revealed, the top
//! of a library a scry ordered or a "put on top" placed there. The engine
//! now records that per card ([`CardInstance::known_to`], stamped by the
//! zones and the reveal effects), and [`pin`] / [`unpin`] wrap any redeal:
//!
//! 1. [`pin`] takes the cards `seat` knows out of the hidden zones — known
//!    library cards with their index, known opponent-hand cards — plus the
//!    cards a live effect shows `seat` (a revealed library top, a hand under
//!    Telepathy);
//! 2. the redeal deals the rest as before (it sees smaller zones);
//! 3. [`unpin`] puts the pinned cards back where they were and clears the
//!    knowledge marks of the redealt cards (a redealt card is a new guess;
//!    nobody "knows" it).
//!
//! The redeal stays a function of the information set: which cards `seat`
//! knows, and where, is part of what `seat` has seen.
//!
//! `seat`'s own hand is never touched (it is never redealt).

use crate::card::{CardInstance, seat_bit};
use crate::game::GameState;

/// The cards [`pin`] took out, per player: library cards with their index,
/// and opponent-hand cards.
pub(crate) struct Pinned {
    lib: Vec<Vec<(usize, CardInstance)>>,
    hand: Vec<Vec<CardInstance>>,
}

/// Does `seat` know `c` where it sits (a hand or a library)?
#[inline]
pub(crate) fn knows(c: &CardInstance, seat: usize) -> bool {
    c.known_to & seat_bit(seat) != 0
}

/// Take the cards `seat` knows out of every hidden zone (see the module
/// docs). The zones left behind hold exactly the cards `seat` has not seen.
pub(crate) fn pin(g: &mut GameState, seat: usize) -> Pinned {
    let n = g.players.len();
    let mut lib = Vec::with_capacity(n);
    let mut hand = Vec::with_capacity(n);
    for p in 0..n {
        let top_shown = !g.players[p].library.is_empty() && super::view::library_top_known_to(g, p, seat);
        let mut l = Vec::new();
        if top_shown || g.players[p].library.iter().any(|c| knows(c, seat)) {
            let cards = std::mem::take(&mut *g.players[p].library);
            let mut rest = Vec::with_capacity(cards.len());
            for (i, c) in cards.into_iter().enumerate() {
                if knows(&c, seat) || (i == 0 && top_shown) {
                    l.push((i, c));
                } else {
                    rest.push(c);
                }
            }
            *g.players[p].library = rest;
        }
        lib.push(l);
        let mut h = Vec::new();
        if p != seat {
            let all = g.hand_revealed_by_effect(seat, p);
            if all || g.players[p].hand.iter().any(|c| knows(c, seat)) {
                let cards = std::mem::take(&mut *g.players[p].hand);
                let mut rest = Vec::with_capacity(cards.len());
                for c in cards {
                    if all || knows(&c, seat) {
                        h.push(c);
                    } else {
                        rest.push(c);
                    }
                }
                *g.players[p].hand = rest;
            }
        }
        hand.push(h);
    }
    Pinned { lib, hand }
}

/// Put [`pin`]'s cards back where they were, after a redeal of the rest.
/// The redealt cards' knowledge marks clear (every library, every hand but
/// `seat`'s): they are guesses, and a nested search must not take a guess
/// for a card someone saw.
pub(crate) fn unpin(g: &mut GameState, seat: usize, pinned: Pinned) {
    for (p, (l, h)) in pinned.lib.into_iter().zip(pinned.hand).enumerate() {
        let Some(player) = g.players.get_mut(p) else { break };
        if player.library.iter().any(|c| c.known_to != 0) {
            for c in player.library.iter_mut() {
                c.known_to = 0;
            }
        }
        if p != seat && player.hand.iter().any(|c| c.known_to != 0) {
            for c in player.hand.iter_mut() {
                c.known_to = 0;
            }
        }
        if !l.is_empty() {
            let cards = &mut *player.library;
            for (i, c) in l {
                let at = i.min(cards.len());
                cards.insert(at, c);
            }
        }
        if !h.is_empty() {
            (*player.hand).extend(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::KNOWN_ALL;
    use crate::server::bot::{EvalWeights, redeal_hidden};
    use crate::table_selfplay::{Mode, mode_template};
    use rand::SeedableRng;

    /// A sealed opening table with seven cards in every hand, libraries
    /// shuffled first as a game start does (which clears any placement
    /// knowledge the template's construction left).
    fn dealt(seed: u64) -> GameState {
        let mut g = mode_template(Mode::SealedSos, seed);
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        for p in &mut g.players {
            p.library.shuffle(&mut rng);
            let split = p.library.len() - 7;
            let hand: Vec<_> = p.library.split_off(split);
            p.hand.extend(hand);
        }
        g
    }

    /// [`dealt`] with no seat prompting: effects resolve through the decider
    /// instead of suspending for a UI answer.
    fn headless(seed: u64) -> GameState {
        let mut g = dealt(seed);
        for p in &mut g.players {
            p.wants_ui = false;
        }
        g
    }

    fn names(cards: &[CardInstance]) -> Vec<(u32, &'static str)> {
        cards.iter().map(|c| (c.id.0, c.definition.name)).collect()
    }

    /// The zones stamp the record: a card from a public zone is known to
    /// all in hand and library; a library placement is known to the owner;
    /// a shuffle forgets every position.
    #[test]
    fn the_zones_stamp_and_a_shuffle_clears_the_record() {
        let mut g = dealt(3);
        assert!(g.players[1].hand.iter().all(|c| c.known_to == 0), "a drawn hand is unknown");
        // Hand -> graveyard -> hand: public on the way, known to all after.
        let c = g.players[1].hand.remove(0);
        g.players[1].graveyard.push(c);
        let c = g.players[1].graveyard.pop().unwrap();
        assert_eq!(c.known_to, KNOWN_ALL);
        g.players[1].hand.push(c);
        assert_eq!(g.players[1].hand.last().unwrap().known_to, KNOWN_ALL);
        // Hand -> top of library (a Brainstorm put-back): the owner's bit only.
        let c = g.players[1].hand.remove(0);
        g.players[1].library.insert(0, c);
        assert_eq!(g.players[1].library[0].known_to, seat_bit(1));
        // A reorder (scry) adds the owner's bit to a card already there.
        let c = g.players[1].library.remove(3);
        g.players[1].library.insert(0, c);
        assert_eq!(g.players[1].library[0].known_to, seat_bit(1));
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        g.players[1].library.shuffle(&mut rng);
        assert!(g.players[1].library.iter().all(|c| c.known_to == 0), "a shuffle forgets");
    }

    /// A hand reveal marks the cards in the hand *then*, not ones drawn after.
    #[test]
    fn a_reveal_marks_the_hand_it_saw() {
        let mut g = dealt(5);
        g.note_hand_seen(0, 1);
        assert!(g.players[1].hand.iter().all(|c| knows(c, 0)));
        assert!(g.players[1].hand.iter().all(|c| !knows(c, 2)));
        let top = g.players[1].library.remove(0);
        g.players[1].hand.push(top);
        assert!(!knows(g.players[1].hand.last().unwrap(), 0), "a later draw stays unknown");
    }

    /// The point: a card seat 0 knows survives every redeal where it was,
    /// and the cards it does not know are redealt as before.
    #[test]
    fn a_redeal_keeps_what_the_seat_knows() {
        let w = EvalWeights { determinize: 1, known_cards: true, ..EvalWeights::default() };
        for seed in 0..6 {
            let mut g = dealt(seed);
            // Seat 0 saw two cards of seat 1's hand, and seat 1's top three.
            for c in g.players[1].hand.iter_mut().take(2) {
                c.known_to |= seat_bit(0);
            }
            for c in g.players[1].library.iter_mut().take(3) {
                c.known_to |= seat_bit(0);
            }
            // Seat 0 scried its own top card.
            g.players[0].library[0].known_to |= seat_bit(0);
            let known_hand = names(&g.players[1].hand[..2]);
            let known_top = names(&g.players[1].library[..3]);
            let own_top = g.players[0].library[0].id;
            let mut moved = false;
            for salt in 0..8 {
                let mut d = g.clone();
                redeal_hidden(&mut d, 0, salt, &w);
                let hand = names(&d.players[1].hand);
                assert!(known_hand.iter().all(|k| hand.contains(k)), "seed {seed} salt {salt}");
                assert_eq!(names(&d.players[1].library[..3]), known_top, "seed {seed} salt {salt}");
                assert_eq!(d.players[0].library[0].id, own_top);
                assert_eq!(d.players[1].hand.len(), g.players[1].hand.len());
                assert_eq!(d.players[1].library.len(), g.players[1].library.len());
                moved |= names(&d.players[1].hand) != names(&g.players[1].hand);
            }
            assert!(moved, "the unknown cards are still redealt");
        }
    }

    /// Still a function of the information set: two tables that differ only
    /// in an unknown card of the opponent's hand redeal identically.
    #[test]
    fn the_known_redeal_reads_no_unknown_card() {
        let w = EvalWeights { determinize: 1, known_cards: true, ..EvalWeights::default() };
        let mut a = dealt(9);
        a.players[1].hand[0].known_to |= seat_bit(0);
        let mut b = a.clone();
        // Swap an unknown hand card with an unknown library card in `b`.
        let h = b.players[1].hand.remove(3);
        let l = b.players[1].library.remove(10);
        b.players[1].hand.insert(3, l);
        b.players[1].library.insert(10, h);
        for c in b.players[1].library.iter_mut() {
            c.known_to = 0;
        }
        for c in a.players[1].library.iter_mut() {
            c.known_to = 0;
        }
        for salt in 0..4 {
            let (mut x, mut y) = (a.clone(), b.clone());
            redeal_hidden(&mut x, 0, salt, &w);
            redeal_hidden(&mut y, 0, salt, &w);
            let key = |g: &GameState| {
                let mut h = names(&g.players[1].hand);
                h.sort();
                (h, names(&g.players[1].library))
            };
            assert_eq!(key(&x), key(&y), "salt {salt}");
        }
    }

    /// Flag off, the record is ignored: the redeal is the historical one.
    #[test]
    fn flag_off_is_the_historical_redeal() {
        let mut g = dealt(4);
        for c in g.players[1].hand.iter_mut() {
            c.known_to = KNOWN_ALL;
        }
        let (mut a, mut b) = (g.clone(), g.clone());
        redeal_hidden(&mut a, 0, 7, &EvalWeights { determinize: 1, ..EvalWeights::default() });
        crate::server::bot::determinize_hidden(&mut b, 0, 7);
        assert_eq!(names(&a.players[1].hand), names(&b.players[1].hand));
        assert_eq!(names(&a.players[1].library), names(&b.players[1].library));
    }

    /// 2026-12-12 review: a look at another player's library stamped the
    /// owner's bit, not the looker's. A Portent aimed at seat 1 tells seat 0
    /// the top three and their order; seat 1 learns nothing. Seat 1's own
    /// rearrange still marks seat 1.
    #[test]
    fn a_look_at_another_library_marks_the_looker_not_the_owner() {
        use crate::effect::{Effect, PlayerRef, Value};
        use crate::game::effects::EffectContext;
        let mut g = headless(7);
        let look = Effect::RearrangeTop { who: PlayerRef::Seat(1), amount: Value::Const(3) };
        let mut ev = Vec::new();
        g.run_effect(&look, &EffectContext::for_spell(0, None, 0, 0), &mut ev).unwrap();
        for c in &g.players[1].library[..3] {
            assert!(knows(c, 0), "the looker saw {}", c.definition.name);
            assert!(!knows(c, 1), "the owner did not see {}", c.definition.name);
        }
        assert!(g.players[1].library[3..].iter().all(|c| c.known_to == 0));
        let own = Effect::RearrangeTop { who: PlayerRef::Seat(1), amount: Value::Const(2) };
        let mut g = headless(7);
        g.run_effect(&own, &EffectContext::for_spell(1, None, 0, 0), &mut ev).unwrap();
        assert!(g.players[1].library[..2].iter().all(|c| c.known_to == seat_bit(1)));
    }

    /// 2026-12-12 review: a card reaching a hand from a public place was
    /// never stamped known. A face-up exiled card and a filtered tutor's
    /// revealed find are known to every seat; an any-card tutor's is not.
    #[test]
    fn public_cards_reach_a_hand_known_to_all() {
        use crate::card::SelectionRequirement;
        use crate::effect::{Effect, PlayerRef, ZoneDest};
        use crate::game::effects::EffectContext;
        let ctx = EffectContext::for_spell(1, None, 0, 0);
        let to_hand = ZoneDest::Hand(PlayerRef::Seat(1));
        let mut ev = Vec::new();
        // Exile (face up) -> hand.
        let mut g = headless(9);
        let c = g.players[1].library.remove(0);
        let id = c.id;
        g.exile.push(c);
        g.move_card_to(id, &to_hand, &ctx, &mut ev);
        assert_eq!(g.players[1].hand.iter().find(|c| c.id == id).unwrap().known_to, KNOWN_ALL);
        // A face-down exiled card stays hidden on its way out.
        let mut g = headless(9);
        let mut c = g.players[1].library.remove(0);
        let id = c.id;
        c.face_down = true;
        g.exile.push(c);
        g.move_card_to(id, &to_hand, &ctx, &mut ev);
        assert_eq!(g.players[1].hand.iter().find(|c| c.id == id).unwrap().known_to, 0);
        // A land tutor reveals; a tutor for any card does not. The pick is
        // scripted: the template's decider is no headless auto-picker.
        for (filter, revealed) in [(SelectionRequirement::Land, true), (SelectionRequirement::Any, false)] {
            let mut g = headless(11);
            let pick = g.players[1].library.iter().find(|c| c.definition.is_land()).expect("a land to find").id;
            g.decider = Box::new(crate::decision::ScriptedDecider::new([crate::decision::DecisionAnswer::Search(Some(pick))]));
            let tutor = Effect::Search { who: PlayerRef::Seat(1), filter, to: to_hand.clone() };
            g.run_effect(&tutor, &ctx, &mut ev).unwrap();
            let found = g.players[1].hand.iter().find(|c| c.id == pick).expect("the tutor found the land");
            assert_eq!(found.known_to == KNOWN_ALL, revealed, "{}", found.definition.name);
        }
    }

    /// 2026-12-12 audit: a resolution's target snapshot
    /// (`target_lki_this_resolution`) outlived the resolution and kept
    /// answering `target_lki`. Swords to Plowshares still reads the exiled
    /// creature's power while it resolves; once it has, nothing is kept.
    #[test]
    fn a_targets_last_known_information_ends_with_its_resolution() {
        use crate::game::{GameAction, Target, TurnStep};
        use crate::mana::Color;
        let mut g = headless(13);
        let bear = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let swords = g.add_card_to_hand(0, crate::catalog::swords_to_plowshares());
        g.players[0].mana_pool.add(Color::White, 1);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let life = g.players[1].life;
        g.perform_action(GameAction::CastSpell {
            card_id: swords,
            target: Some(Target::Permanent(bear)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        for _ in 0..4 {
            if g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        assert!(g.battlefield_find(bear).is_none(), "the bear was exiled");
        assert_eq!(g.players[1].life, life + 2, "its power was read as it left");
        assert!(g.target_lki(bear).is_none(), "the snapshot ended with the resolution");
    }
}
