//! Golden traces: the full action/state history of fixed-seed bot games,
//! frozen in the repo.
//!
//! The suite's other tests each pin one rule in a hand-built board. That
//! catches a rule that breaks; it does not catch a *refactor* that quietly
//! changes what a real game does — a reordered iteration, a dropped
//! trigger in a shape nobody wrote a test for, a "pure" optimization that
//! isn't. Those show up here as a diff, because a whole game is compared
//! rather than one assertion.
//!
//! Two properties are being asserted at once:
//!
//! * **Determinism.** Same seed, same trace. The committed file was
//!   produced by a *different process* on a different day, so comparing
//!   against it is a cross-process determinism check: any `HashMap`
//!   iteration order leaking into game logic changes the text, since
//!   `RandomState` reseeds per process.
//! * **Behaviour preservation.** A performance change that moves a trace
//!   isn't behaviour-preserving, whatever the benchmark says.
//!
//! When a rules fix legitimately changes a trace, re-bless it in the same
//! commit and say why in the message:
//!
//! ```text
//! CRAB_BLESS_TRACES=1 cargo nextest run -E 'binary(core_rules)' golden_trace --no-capture
//! ```

use crabomination::catalog as c;
use crabomination::cube::CardFactory;
use crabomination::recommend::trace_game;

/// Turn cap. High enough that these decks finish, low enough that a game
/// which stops finishing fails loudly instead of hanging the suite.
const MAX_ACTIONS: usize = 20_000;

fn deck(spec: &[(CardFactory, usize)]) -> Vec<CardFactory> {
    spec.iter().flat_map(|&(f, n)| std::iter::repeat_n(f, n)).collect()
}

/// Mono-red aggro. Races, so the trace covers attacks, burn and a short
/// game.
fn red() -> Vec<CardFactory> {
    deck(&[
        (c::mountain as CardFactory, 17),
        (c::lightning_bolt, 4),
        (c::shock, 3),
        (c::goblin_guide, 4),
        (c::monastery_swiftspear, 3),
        (c::gray_ogre, 3),
        (c::hill_giant, 3),
        (c::fire_elemental, 2),
        (c::shivan_dragon, 1),
    ])
}

/// Azorius skies. Evasion, removal and a counterspell, so the trace covers
/// the stack, auras and blocks the other deck can't make.
fn white_blue() -> Vec<CardFactory> {
    deck(&[
        (c::plains as CardFactory, 9),
        (c::island, 8),
        (c::wind_drake, 4),
        (c::air_elemental, 3),
        (c::serra_angel, 2),
        (c::baneslayer_angel, 1),
        (c::wall_of_omens, 3),
        (c::pacifism, 3),
        (c::swords_to_plowshares, 3),
        (c::divination, 2),
        (c::counterspell, 2),
    ])
}

const SEED: u64 = 0xC0FFEE;
const GOLDEN: &str = include_str!("golden_trace_seed_c0ffee.txt");

/// Rewrite the committed trace next to this source file. Only runs under
/// `CRAB_BLESS_TRACES=1`; a normal run never touches the repo.
fn bless(name: &str, text: &str) -> bool {
    if std::env::var_os("CRAB_BLESS_TRACES").is_none() {
        return false;
    }
    // `file!()` is workspace-relative but the test's cwd is the package
    // directory, so anchor it on the manifest's parent.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let path = root.join(file!()).parent().unwrap().join(name);
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
    eprintln!("blessed {}", path.display());
    true
}

#[test]
fn red_vs_skies_matches_the_committed_trace() {
    let t = trace_game(&red(), &white_blue(), SEED, MAX_ACTIONS);
    let got = t.text();
    if bless("golden_trace_seed_c0ffee.txt", &got) {
        return;
    }
    if got != GOLDEN {
        // Point at the first divergence rather than dumping two full
        // games: the interesting line is always the first one that moved.
        let (a, b): (Vec<&str>, Vec<&str>) = (GOLDEN.lines().collect(), got.lines().collect());
        let at = a.iter().zip(&b).position(|(x, y)| x != y);
        let msg = match at {
            Some(i) => format!(
                "trace diverges at line {}:\n  expected: {}\n  actual:   {}",
                i + 1,
                a[i],
                b[i]
            ),
            None => format!("trace length changed: expected {} lines, got {}", a.len(), b.len()),
        };
        panic!(
            "{msg}\n\nIf this is an intended rules change, re-bless in the same commit:\n  \
             CRAB_BLESS_TRACES=1 cargo nextest run -E 'binary(core_rules)' golden_trace --no-capture"
        );
    }
}

/// The same seed replayed in-process. Cheap, and it separates two failure
/// modes that would otherwise look identical: a trace that moved between
/// commits (the test above) versus one that isn't reproducible at all.
#[test]
fn the_same_seed_replays_identically() {
    let (a, b) = (
        trace_game(&red(), &white_blue(), 7, MAX_ACTIONS),
        trace_game(&red(), &white_blue(), 7, MAX_ACTIONS),
    );
    if a.digest() != b.digest() {
        let at = a.lines.iter().zip(&b.lines).position(|(x, y)| x != y);
        panic!(
            "same seed produced two different games; first divergence at {:?}:\n  run 1: {:?}\n  \
             run 2: {:?}\n  (lines {} vs {})",
            at,
            at.and_then(|i| a.lines.get(i)),
            at.and_then(|i| b.lines.get(i)),
            a.lines.len(),
            b.lines.len(),
        );
    }
    assert_eq!(a.winner, b.winner);
    assert_eq!(a.turns, b.turns);
}

/// The same seed replayed on several threads *at once*.
///
/// The two tests above replay sequentially on one thread, so neither can see
/// a divergence that only appears when games run **concurrently** — a global
/// cache filled in a different order, a thread-local carried across games, an
/// allocator address that leaks into a key. A ladder run at `--threads 2`
/// flipping one game's winner that `--threads 1` gets right is exactly that
/// shape, and it is invisible to a sequential replay.
///
/// Deliberately runs more threads than a small box has cores, so the workers
/// interleave rather than each getting a quiet core.
#[test]
fn the_same_seed_replays_identically_across_threads() {
    use crabomination::mana::Color;
    use rand::SeedableRng;
    let mut r = rand::rngs::StdRng::seed_from_u64(0xC0BE_5EED);
    let a = crabomination::cube::cube_deck([Color::Red, Color::White], &mut r);
    let b = crabomination::cube::cube_deck([Color::White, Color::Blue], &mut r);
    let traces: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let (a, b) = (&a, &b);
                s.spawn(move || {
                    // Two games per worker, so a stream carried from one game
                    // into the next on the same thread also shows up.
                    [
                        trace_game(a, b, 21, MAX_ACTIONS),
                        trace_game(a, b, 21, MAX_ACTIONS),
                    ]
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let first = &traces[0];
    for (i, t) in traces.iter().enumerate().skip(1) {
        if t.digest() != first.digest() {
            let at = first.lines.iter().zip(&t.lines).position(|(x, y)| x != y);
            panic!(
                "replay {i} diverged from replay 0 under concurrency; first divergence at \
                 {at:?}:\n  run 0: {:?}\n  run {i}: {:?}\n  (winners {:?} vs {:?})",
                at.and_then(|j| first.lines.get(j)),
                at.and_then(|j| t.lines.get(j)),
                first.winner,
                t.winner,
            );
        }
    }
}

/// The ladder pair that used to break its own mirror, replayed concurrently.
///
/// `bot_ladder --a gang --b gang --decks all --games 400 --seed 21` reported a
/// self-mirror pair that did *not* split — a pair whose two halves are the
/// same game with the seats relabelled. `CRAB_PAIR_SWEEPS=1` named it:
/// archetype "cube RW" (the seed-21 cube pool's third pair), job seed
/// 25769803807, pair 5, pair seed **1663341901257141384**. At `--threads 1` it
/// always split; at 2 and 3 it flipped, in both directions, run to run.
///
/// The cause was `GameState::restart_game` (CR 728): it rebuilds the state
/// with `GameState::new`, whose `GameRng` is `from_entropy`, so a seeded game
/// that restarts drew its post-restart deal from OS entropy. This game
/// restarts, which is why it and only it broke. Sequential replays could not
/// see it because both halves of a pair then drew from the same entropy
/// stream in the same order often enough to agree.
#[test]
fn the_ladder_pair_that_breaks_its_mirror() {
    use crabomination::cube::{cube_deck, random_color_pair};
    use rand::SeedableRng;
    const PAIR_SEED: u64 = 1_663_341_901_257_141_384;
    // `bot_ladder::cube_archetypes(21, 8)`, third entry.
    let deck = {
        let mut r = rand::rngs::StdRng::seed_from_u64(21 ^ 0xC0BE_5EED);
        let mut d = Vec::new();
        for _ in 0..3 {
            let colors = random_color_pair(&mut r);
            d = cube_deck(colors, &mut r);
        }
        d
    };
    let traces: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let deck = &deck;
                s.spawn(move || {
                    [
                        trace_game(deck, deck, PAIR_SEED, 50_000),
                        trace_game(deck, deck, PAIR_SEED, 50_000),
                    ]
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let first = &traces[0];
    for (i, t) in traces.iter().enumerate().skip(1) {
        if t.digest() != first.digest() {
            let at = first.lines.iter().zip(&t.lines).position(|(x, y)| x != y);
            panic!(
                "replay {i} diverged; first divergence at {at:?}:\n  run 0: {:?}\n  \
                 run {i}: {:?}\n  (winners {:?} vs {:?}, turns {} vs {})",
                at.and_then(|j| first.lines.get(j)),
                at.and_then(|j| t.lines.get(j)),
                first.winner,
                t.winner,
                first.turns,
                t.turns,
            );
        }
    }
}

/// A different seed has to produce a different game — otherwise the two
/// tests above would pass on an engine that ignores its seed entirely.
#[test]
fn different_seeds_produce_different_games() {
    let a = trace_game(&red(), &white_blue(), 7, MAX_ACTIONS);
    let b = trace_game(&red(), &white_blue(), 8, MAX_ACTIONS);
    assert_ne!(a.digest(), b.digest(), "seed is not reaching the shuffle");
}

/// Breadth without bulk: five more seeds pinned by digest. Committing five
/// more full traces would be ~200 KB of text nobody reads; a digest still
/// fails when the engine drifts, and the readable diff is one test up.
///
/// `(seed, winner, turns, actions, digest)`.
// Re-pinned 2026-08-09: `EvalWeights::default()` adopted `determinize: 1`
// (task #25), so the default bot's sims redeal hidden zones and three of
// the five seeded games legitimately take different lines. Deliberate
// behaviour change, not drift.
const DIGESTS: &[(u64, Option<usize>, u32, usize, u64)] = &[
    // Re-blessed 2026-09-28 (CR 115.4): the red deck's burn named a bare
    // slot that also accepted lands and artifacts; its target lists shrank,
    // so seeds 1, 3 and 4 take different arbitrary lines. Every winner, turn
    // count and action count is unchanged.
    // Re-blessed 2026-09-25 for the lockdown-Aura fix: the bot read a 0/0
    // Aura granting any keyword as beneficial, so the skies deck's three
    // Pacifisms went on its OWN best creature (or, with none, were never
    // cast). They now lock down the aggro deck's attackers: seeds 1 and 3
    // FLIP to seat 1 and run longer (19 -> 24 and 19 -> 42 turns), seed 4
    // keeps its winner two turns sooner, seed 5 keeps its winner two turns
    // later. Seed 2 and the full committed trace are untouched.
    // Seeds 1, 2 and 5 moved when `determinize_hidden` began sorting
    // hidden zones before redealing them (see the commit). Every winner
    // is unchanged; only the lines differ, which is what an honest-redeal
    // change looks like -- the searches make a different arbitrary guess,
    // not a better or worse one. Seeds 3 and 4 are untouched.
    // Re-blessed 2026-09-05 for the round-56 adoptions (the block chain,
    // +5.8 on the ladder, and the wide attack chain, +0.5): every seat now
    // finds sim-priced blocks — gangs on a bare menu above all — where the
    // greedy trade table declared nothing, so combats trade where they
    // used to connect. Seeds 1 and 2 keep their winners and end a few
    // actions apart (281 -> 277, 384 -> 434); seeds 3 and 4 FLIP to seat
    // 1 and run far longer (21 -> 32 turns, 13 -> 24) — the aggro deck's
    // early swings are now blocked instead of raced, and the skies deck
    // wins the long game. Seed 5 and no other line are untouched. The
    // full committed trace moved at one line, a turn-7 block declaration.
    // Re-blessed 2026-09-05 for the round-60 adoption (the open-board
    // attack shortcut on the default: no loss on sealed, cube and fixed,
    // -4.1 % wall clock): on a board with no opposing creature the greedy
    // declaration is taken without the sim, and these two red decks meet
    // that board every early turn — the sim's occasional hold-back of a
    // Goblin Guide (its trigger cards the opponent) is gone. Seed 1 keeps
    // its winner and runs longer (11 -> 19 turns, 277 -> 460 actions);
    // seed 4 keeps its winner and runs shorter (24 -> 22, 580 -> 541);
    // seed 5 keeps its winner and races faster (9 -> 7, 223 -> 181).
    // Seeds 2 and 3 and the full committed trace are untouched.
    // Re-blessed 2026-12-25 (bisected): the greedy block plan queues the damage
    // a blocker deals, not its toughness, so a wall no longer counts as the
    // kill. Seed 1 flips to seat 0 and is shorter (24 -> 11 turns).
    (1, Some(0), 11, 273, 0xd801_a5e3_a234_896d),
    // Re-blessed Aug 2026 for the CR 510.4/510.5 combat-damage fix: the step
    // loop used to skip a whole attacker/blocker pairing whenever the attacker
    // dealt no damage in that step, so a first striker that failed to kill its
    // blocker was never struck back. Seeds 2 and 3 now trade in combat where
    // a first striker previously walked away, which ends both games in fewer
    // actions (392 -> 384, 459 -> 439). Both winners and both turn counts are
    // unchanged; seeds 1, 4 and 5 are untouched.
    // Re-blessed 2026-08-19 for the desperation-chump-block adoption
    // (round 43, +0.9 on the ladder): seed 2's game contains a board
    // where a seat within two swings of dead now chumps instead of
    // taking it. Same winner, same turn and action counts — only the
    // digest differs, which is what a single changed block looks like.
    // Re-blessed 2026-08-26 for the per-colour affordability budget: the
    // bot's pre-filter used to offer a spell whenever *some* source made
    // each of its colours, so `{G}{G}` off a lone Forest reached the pick
    // site and was thrown away by the engine's payment. Seed 2 contains one
    // such offer; the bot now takes its next line instead. Same winner, same
    // turn count, same action count — only the digest moves, and the filter
    // is sound by measurement (zero cases where `could_pay_cost` accepts a
    // cost the budget rejects, over 21 pool/seed configurations).
    (2, Some(1), 18, 427, 0xd956_f1d0_61b5_c27c),
    // Re-blessed 2026-08-26 for the combat-planner legality fixes: the block
    // planner used to assemble batches `declare_blockers` rejects (a landwalk
    // it could not see, a gang pass that skipped the pair gate, menace read
    // off the printed keyword set instead of the computed one), and the
    // engine rejects the *batch* — so the defender blocked with nothing. It
    // blocks now, and seed 3 runs two turns longer (19 -> 21, 439 -> 484
    // actions) for the same winner. Seeds 1, 2, 4 and 5 are untouched.
    // Re-blessed 2026-09-04 for the attack-chain adoption (round 55, +2.3
    // on the ladder): the default's attack search now also offers a
    // declaration grown one creature at a time from nobody, and seed 3
    // contains one board where that set out-scores the holdback menu.
    // Same winner, same turn count, one action fewer (484 -> 483); seeds
    // 1, 2, 4 and 5 and the full committed trace are untouched.
    // Re-blessed 2026-09-05 for the round-58 adoption (the wide chain's
    // pair move only from an empty greedy and only after the singles tie;
    // no loss over four ladder seeds, -14.9 % wall clock): seed 3 holds
    // one board where the pair move used to out-score the singles beside
    // a non-empty greedy declaration. Same winner, same turn count, same
    // action count — only the digest moves; seeds 1, 2, 4 and 5 and the
    // full committed trace are untouched.
    // Re-blessed 2026-09-07 for the round-68 adoption (the attack sim's
    // main-phase casts capped at one per sim; no loss over four ladder
    // seeds plus cube and fixed, 0.86 / 0.84 of the sealed / cube wall
    // clock): the sim no longer plays the opponent's second and third
    // spells of their next main phase, so a hold-back priced against a
    // fully deployed crack-back is priced against its first card. Seed 3
    // FLIPS back to seat 0 and runs far shorter (32 -> 19 turns, 737 ->
    // 451 actions) — the aggro deck races where round 56's block-heavy
    // line let the skies deck win the long game; seed 4 keeps its winner
    // and ends two turns sooner (22 -> 20, 541 -> 504). Seeds 1, 2 and 5
    // are untouched; the full committed trace moves.
    (3, Some(1), 42, 885, 0x9579_6edc_7e2a_fff0),
    // Re-blessed 2026-08-22 for the slot-walk targeting fix: the filtered
    // auto-target path used to take the first legal permanent in
    // battlefield order, so Swords to Plowshares ("target creature", an
    // unrestricted filter) picked by board position rather than by side.
    // Seat 1 now aims it at seat 0 deterministically instead of by luck of
    // ordering, and seed 4's game ends in two fewer actions (330 -> 328).
    // Same winner, same turn count; seeds 1, 2, 3 and 5 are untouched,
    // which is what a targeting fix rather than a rules change looks like.
    (4, Some(1), 18, 450, 0x053e_ebbd_5620_c2b5),
    // Re-blessed 2026-10-06 (CR 704.3 — the loss SBAs no longer run inside a
    // mid-resolution sweep): seed 5's lethal spell finishes resolving and
    // reaches its owner's graveyard before the real sweep ends the game,
    // where the game used to end inside its resolution with the card on
    // nowhere. Same winner, turns and actions; the final line's graveyard
    // count is the only change. Seeds 1-4 untouched.
    (5, Some(0), 9, 229, 0xd27e_a1a9_34a8_d254),
    // Re-blessed 2026-11-29 (CR 509.1): in a duel the defender declares
    // blockers before anyone has priority in the declare blockers step, so
    // the attacker's pass ahead of the declaration is gone — one action
    // fewer per blocked combat. Every winner and turn count is unchanged.
];

#[test]
fn seeded_games_match_their_digests() {
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    for &(seed, winner, turns, actions, digest) in DIGESTS {
        let t = trace_game(&red(), &white_blue(), seed, MAX_ACTIONS);
        rows.push(format!(
            "    ({seed}, {:?}, {}, {}, {:#018x}),",
            t.winner,
            t.turns,
            t.lines.len(),
            t.digest()
        ));
        if (t.winner, t.turns, t.lines.len(), t.digest()) != (winner, turns, actions, digest) {
            bad.push(seed);
        }
    }
    if !bad.is_empty() {
        panic!(
            "seeds {bad:?} drifted. Current values (paste into DIGESTS, with a \
             one-line justification in the commit):\n{}",
            rows.join("\n")
        );
    }
}

/// The pool that broke, and the one the hand-built decks above cannot
/// stand in for: two seeded cube decks, traced twice. `--decks cube` played
/// a different game on every run until `841dd40b`, because `RandomState`
/// reseeds every `HashMap` — per process *and* per instance — and ~110 of
/// the engine's maps are locals the field-by-field survey never reached.
/// The decks here draw from the whole cube pool, so they touch card paths
/// `red()` / `white_blue()` never do.
#[test]
fn a_seeded_cube_pairing_replays_identically() {
    use crabomination::mana::Color;
    use rand::SeedableRng;
    let decks = || {
        let mut r = rand::rngs::StdRng::seed_from_u64(0xC0BE_5EED);
        let a = crabomination::cube::cube_deck([Color::Red, Color::Black], &mut r);
        let b = crabomination::cube::cube_deck([Color::White, Color::Blue], &mut r);
        (a, b)
    };
    let (a1, b1) = decks();
    let (a2, b2) = decks();
    assert_eq!((&a1, &b1), (&a2, &b2), "cube deck construction is not seeded");
    let (t1, t2) = (
        trace_game(&a1, &b1, 11, MAX_ACTIONS),
        trace_game(&a2, &b2, 11, MAX_ACTIONS),
    );
    if t1.digest() != t2.digest() {
        let at = t1.lines.iter().zip(&t2.lines).position(|(x, y)| x != y);
        panic!(
            "a cube game is not reproducible; first divergence at {at:?}:\n  run 1: {:?}\n  \
             run 2: {:?}",
            at.and_then(|i| t1.lines.get(i)),
            at.and_then(|i| t2.lines.get(i)),
        );
    }
}

/// The simulator's battlefield bound (`recommend::MAX_BATTLEFIELD`): a
/// Scute Swarm landfall board doubled past a thousand copies at cube seed 43
/// and the 50,000-action cap was hours away (ENGINE_BACKLOG, 2026-09-08).
/// Both driver loops read `stop_reason`, in the loop's own order.
#[test]
fn a_board_past_max_battlefield_ends_the_game_as_a_cap() {
    use crabomination::game::two_player_game;
    use crabomination::recommend::{MAX_BATTLEFIELD, STALE_ROUNDS, StopReason, stop_reason};
    let mut g = two_player_game();
    for _ in 0..MAX_BATTLEFIELD {
        g.add_card_to_battlefield(0, c::grizzly_bears());
    }
    assert_eq!(g.battlefield.len(), MAX_BATTLEFIELD);
    assert_eq!(stop_reason(&g, 0, 50_000, 0), None, "at the bound the game plays on");
    g.add_card_to_battlefield(0, c::grizzly_bears());
    assert_eq!(stop_reason(&g, 0, 50_000, 0), Some(StopReason::BoardCap));
    // The action cap and the rules win over it; staleness comes after.
    assert_eq!(stop_reason(&g, 50_000, 50_000, 0), Some(StopReason::ActionCap));
    assert_eq!(stop_reason(&g, 0, 50_000, STALE_ROUNDS), Some(StopReason::BoardCap));
    g.game_over = Some(Some(0));
    assert_eq!(stop_reason(&g, 0, 50_000, 0), Some(StopReason::GameOver));
}

/// `SimCost` counts a BOARD cap apart from an action cap, and the sweep's
/// verdict depends on it.
///
/// They were one `action_capped` bucket, which made the board cap the one
/// undecided shape a longer run can never clear: the robustness sweep's answer
/// to "is this cap a defect?" is "re-run the cell with a bigger
/// `CRAB_MAX_ACTIONS`", and a Krenko board doubles past 1,024 permanents in a
/// single activation whatever the budget. `cube` and `all` seed 1169 are the
/// worked example — 1,967 Goblins at turn 29 — and they read as ten defects
/// until the two were split.
#[test]
fn a_board_cap_is_counted_apart_from_an_action_cap() {
    use crabomination::recommend::{SimCost, StopReason};
    let mut cost = SimCost::default();
    for stop in [StopReason::BoardCap, StopReason::BoardCap, StopReason::ActionCap] {
        cost.count_stop(stop, true);
    }
    assert_eq!(cost.board_capped, 2, "both runaway boards");
    assert_eq!(cost.action_capped, 1, "and only the action-capped one here");
    assert_eq!(cost.no_legal_move, 0);
    assert_eq!(cost.draws, 0);
}

/// The pair the 2026-09-09 fresh-seed sweep capped at 6,001 actions: seed
/// 726's cube pool, archetype 6, pair seed 11400714845093003057 — two
/// Portable Holes and a Leonin Relic-Warder cycling three boards. With the
/// Warder's "you may" restored and the bot declining a removal aimed at its
/// own permanent, the game decides; and if it ever loops again, the period
/// watchdog draws it long before the cap.
#[test]
fn the_two_hole_relic_warder_pair_decides() {
    use crabomination::cube::{cube_deck, random_color_pair};
    use rand::SeedableRng;
    let mut r = rand::rngs::StdRng::seed_from_u64(726 ^ 0xC0BE_5EED);
    let mut deck = Vec::new();
    for _ in 0..7 {
        let colors = random_color_pair(&mut r);
        deck = cube_deck(colors, &mut r);
    }
    assert!(deck.iter().any(|f| f().name == "Leonin Relic-Warder"), "the pool moved");
    let t = trace_game(&deck, &deck, 11_400_714_845_093_003_057, 6_000);
    assert!(t.lines.len() < 6_000, "ran to the cap again: {} lines", t.lines.len());
    assert!(t.winner.is_some(), "not decided after {} lines, turn {}", t.lines.len(), t.turns);
}

/// The pair the 2026-09-09 fresh-seed sweep aborted on the `AB_DAMAGE` gate
/// audit: seed 729's cube pool, archetype 2, pair seed 6018027449014118342 —
/// a summoning-sick Crystalline Crawler paid `{R}` for a Pyrite Spellbomb
/// the bot's mana estimate had gated off. Debug assertions are on in this
/// binary, so the game replaying to a decision is the audit passing.
#[test]
fn the_sick_crawler_pair_passes_the_gate_audit() {
    use crabomination::cube::{cube_deck, random_color_pair};
    use rand::SeedableRng;
    let mut r = rand::rngs::StdRng::seed_from_u64(729 ^ 0xC0BE_5EED);
    let mut deck = Vec::new();
    for _ in 0..3 {
        let colors = random_color_pair(&mut r);
        deck = cube_deck(colors, &mut r);
    }
    assert!(deck.iter().any(|f| f().name == "Crystalline Crawler"), "the pool moved");
    let t = trace_game(&deck, &deck, 6_018_027_449_014_118_342, 6_000);
    assert!(t.winner.is_some(), "not decided after {} lines, turn {}", t.lines.len(), t.turns);
}

/// The pair the 2026-09-09 fresh-seed sweep aborted on the `AB_SELF_COUNTER`
/// gate audit: `all` seed 737's cube pool, archetype 3 (job `0x7_00000345`,
/// pair 4, seed 8709371159938462617) — a summoning-sick Wall of Roots paid
/// `{G}` for a Basking Broodscale activation the bot's mana estimate had
/// gated off, its `Seq`-wrapped counter mana invisible to a bare `AddMana`
/// match. Same audit-in-the-test-binary shape as the Crawler pair above.
#[test]
fn the_sick_wall_of_roots_pair_passes_the_gate_audit() {
    use crabomination::cube::{cube_deck, random_color_pair};
    use rand::SeedableRng;
    let mut r = rand::rngs::StdRng::seed_from_u64(737 ^ 0xC0BE_5EED);
    let mut deck = Vec::new();
    for _ in 0..4 {
        let colors = random_color_pair(&mut r);
        deck = cube_deck(colors, &mut r);
    }
    assert!(deck.iter().any(|f| f().name == "Wall of Roots"), "the pool moved");
    let t = trace_game(&deck, &deck, 8_709_371_159_938_462_617, 6_000);
    assert!(t.winner.is_some(), "not decided after {} lines, turn {}", t.lines.len(), t.turns);
}


/// Fixed-seed Commander pods, pinned across processes the way
/// [`DIGESTS`] pins the duels: the in-process replay test
/// (`pod::tests::a_seeded_pod_game_replays_identically`) cannot see a
/// `HashMap` order or an unseeded draw that differs per process, and a pod's
/// seat walks, APNAP orders and fan-outs are the new places for one. Each row
/// is (seats, seed, winner, actions, plays, turns); a change that moves a pod
/// game updates the row in the same commit, with a one-line justification.
type PodDigest = (usize, u64, Option<usize>, usize, usize, u32);
const POD_DIGESTS: &[PodDigest] = &[
    // 2026-11-22: 1624 -> 1471 actions, 224 -> 210 plays, 46 -> 38 turns — equip
    // auto-taps its cost (CR 602.2b), so the bots equip at all (moved by that
    // change alone: reverting it restores the old row).
    // 2026-11-23: 1471 -> 1708 actions, 210 -> 237 plays, 38 -> 50 turns —
    // `pick_sacrifice_value` scores passing with the stack settled
    // (`pass_baseline`) and skips end-of-turn-only gains (moved by that change
    // alone: reverting it restores the 2026-11-22 rows).
    // 2026-12-04: 1708 -> 1709 actions, 237 -> 238 plays — Chandra, Torch of
    // Defiance's +1 casts during resolution (Krark's list; moved by it alone).
    // 2026-12-15: 1709 -> 1716 actions — equip / reconfigure use the stack
    // (CR 602.2a): a round of priority passes per equip; plays, turns, winner
    // unchanged.
    // 2026-12-20: 1716 -> 1749 actions, 238 -> 246 plays — rebound is CR
    // 702.88a's optional cast in Commander games (`rebound.rs`; moved by it alone).
    // 2026-12-21: 1749 -> 1801 actions, 246 -> 255 plays, 50 -> 52 turns — pod
    // combat heuristics read computed P/T (CR 613.4, `heuristic_pt.rs` and the
    // walker redirect; the two commits together, not bisected between them).
    // 2026-12-22: 1801 -> 1803 actions, 255 -> 257 plays — a Commander game's
    // keyword triggers use the stack (CR 503.1, `keyword_ticks.rs`); turns and
    // winner unchanged.
    // 2026-12-23: 1803 -> 1776 actions — the attacked seats declare blocks
    // before anyone has priority (CR 509.1, `declare_first.rs`): fewer passes,
    // the same game.
    // 2026-12-24: 1776 -> 2008 actions, 257 -> 311 plays, 52 -> 58 turns — a pod's
    // payment and mana estimate count what each source makes (CR 601.2g,
    // `game/live_mana.rs`): a Sol Ring pays two, a Signet counts at all.
    // 2026-12-24: 2008 -> 2027 actions, 311 -> 324 plays — Yavimaya Elder and
    // Ranger of Eos search once, Loran's draw is an opponent's (`commander_texts.rs`,
    // the only definitions changed in these decks; not bisected further).
    // 2026-12-25: 2027 -> 2026 actions — a blocker's power, not its toughness,
    // is what the greedy block plan deals (bisected).
    // 2026-12-25: 2026 -> 1542 actions, 323 -> 226 plays, 58 -> 42 turns — whose
    // side an aim nobody makes takes (`player_slot_is_hostile`, a "0 - X" pump, a
    // life gift); same winner, not bisected further.
    // 2026-12-26: seat 0 at 1542 / 226 / 42 -> seat 2 at 1887 / 278 / 55 — ~45 more
    // `commander_texts.rs` rows and the rulings fixes behind them; not bisected.
    // 2026-12-27: seat 2 at 1887 / 278 / 55 -> seat 0 at 2124 / 317 / 64 — what a pod bot does with its
    // permanents' abilities (`server/{seal,idle_value,combat_ability,answer_ability}.rs`); not bisected.
    // 2026-12-27: a small creature with a tap ability the bot would use stays
    // home from an attack (`tap_maker::wants_its_tap`; moved by it alone).
    // 2026-12-28: 1477 -> 1388 actions, 211 -> 195 plays, 40 -> 38 turns — a pod bot weighs what it never
    // did (cards it may play from exile, plot, whom an Aura is for, bites, instants in combat, X targets;
    // ENGINE_BACKLOG "two-hundred-sixtieth"); not bisected between them.
    (3, 0x903_0001, Some(0), 1388, 195, 38),
    // 2026-11-23: 3392 -> 3911 actions, 363 -> 455 plays, 67 -> 77 turns, seat
    // 0 -> seat 2 — the same sacrifice-baseline change.
    // 2026-12-03: 3911 -> 3845 actions (plays, turns, winner unchanged) — a
    // step trigger whose CR 603.4 intervening "if" is false no longer goes on
    // the stack (`shortcut::intervening_if`), so fewer priority passes.
    // 2026-12-04: seat 2 at 3845 / 455 / 77 -> seat 1 at 3658 / 420 / 83 — the
    // rulings pass 1251-1450 fixes, not bisected further (Chandra alone left
    // this row unmoved).
    // 2026-12-11: 3658 -> 3657 actions, 420 -> 419 plays — a "you may pay" a
    // seat has no way to pay is no longer asked (CR 118.3, `may_cost.rs`).
    // 2026-12-18: seat 1 at 3657 / 419 / 83 -> seat 0 at 3954 / 465 / 92 — a
    // pod seat swings before its precombat casts when the swing is lethal
    // through every chump (`server/lethal_swing.rs`; moved by it alone).
    // 2026-12-20: 3954 -> 3958 actions, 465 -> 463 plays — the same rebound cast.
    // 2026-12-21: seat 0 at 3958 / 463 / 92 -> seat 1 at 3258 / 335 / 72 — the
    // same computed-P/T reads.
    // 2026-12-22: 3258 -> 3346 actions, 335 -> 341 plays — a headless spell aims
    // at the ranked opponent, not the lowest seat (`targeting.rs`); turns and
    // winner unchanged.
    // 2026-12-23: 3346 -> 3763 actions, 341 -> 422 plays, 72 -> 75 turns — a
    // trigger behind another's target ask is asked for its own (CR 603.3d; moved
    // by it alone). Then 3763 -> 3704, the same blocks.
    // 2026-12-23: 3704 -> 3705 actions, 422 -> 423 plays — a repeated kicker is
    // part of the one payment (CR 601.2f, every seat's Everflowing Chalice), or
    // Judith's Balefire Dragon as printed; not bisected, winner and turns unchanged.
    // 2026-12-24: a "deals combat damage to a player" trigger resolves though the
    // blow put that player out (CR 608.2b: "that player" isn't a target).
    // 2026-12-24: 3660 -> 3244 actions, 419 -> 345 plays, 74 -> 72 turns — the same payments.
    // 2026-12-26: the same change. Then 3058 -> 3052 actions, 322 -> 320 plays: the next
    // run's `commander_texts.rs` rows and CR 603.4 rechecks; not bisected.
    (4, 0x903_0002, Some(1), 3052, 320, 67),
];

#[test]
fn seeded_commander_pods_match_their_digests() {
    use crabomination::pod::{build_pod_template, play_one_pod_game, pod_field};
    use crabomination::recommend::Pilot;
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    let runs: &[(usize, u64)] = &[(3, 0x903_0001), (4, 0x903_0002)];
    for &(seats, seed) in runs {
        let t = build_pod_template(&pod_field(seats));
        let o = play_one_pod_game(&t, &vec![Pilot::default(); seats], seats.max(4) * 1_000, seed);
        let row = (seats, seed, o.winner, o.actions, o.plays, o.turns);
        rows.push(format!("    ({seats}, {seed:#x}, {:?}, {}, {}, {}),", o.winner, o.actions, o.plays, o.turns));
        if !POD_DIGESTS.contains(&row) {
            bad.push(seed);
        }
    }
    if !bad.is_empty() {
        panic!(
            "pod seeds {bad:x?} drifted. Current values (paste into POD_DIGESTS, with a \
             one-line justification in the commit):\n{}",
            rows.join("\n")
        );
    }
}
