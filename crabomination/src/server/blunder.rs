//! Blunder benchmark: fixed positions where one class of play is plainly
//! wrong, scored on the move the pilot makes rather than on a line a solver
//! certifies (`bot_puzzles --blunders`).
//!
//! The outcome puzzles in [`super::puzzle`] ask "can you find the win?",
//! which a pilot that plays ordinary turns badly can still pass. This judges
//! the obviously bad plays the user reported (attacking with a 0-power
//! creature, leaving no blocker home against aggro, removal on the wrong
//! body), each on a position that isolates it.
//!
//! # Checks, and the twin that keeps them honest
//!
//! An item is a position plus [`Check`]s over what seat 0 did in a window
//! (the rest of this turn, or through the opponent's next one) and where the
//! board ended up. A do-nothing bot passes a "never do X" check, so every
//! such item has a **twin** with one fact changed so X becomes right (the
//! 0/4 gains an attack trigger; the deathtouch blocker is tapped), and a
//! pair scores only when both halves pass. Outcome checks ([`Check::Alive`],
//! [`Check::Dies`]) fail under a do-nothing pilot by construction and need
//! no twin; `the_null_pilot_fails_every_pair_and_every_solo_item` enforces
//! both.
//!
//! The opponent is the default heuristic, latched to any declaration the
//! position already contains, exactly as in [`super::puzzle::play_with`].

use crate::card::{
    CardDefinition, CardId, CardType, CounterType, EventKind, EventScope, EventSpec, Keyword, TriggeredAbility,
};
use crate::catalog;
use crate::mana::{cost, generic};
use crate::effect::{Effect, Selector, Value};
use crate::game::types::TurnStep;
use crate::game::{Attack, AttackTarget, GameAction, GameState, Target, drain_stack, two_player_game};

use super::bot::Bot;
use super::puzzle::synced_bot;

/// The decision class an item tests, so a failure names a picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// Which creatures attack.
    Attack,
    /// Keeping blockers home against a crack-back.
    HoldBack,
    /// Which creatures block.
    Block,
    /// Which body the removal goes on.
    Removal,
    /// Instant-speed plays on the opponent's turn.
    Instant,
    /// Spending the mana there is.
    Mana,
    /// Aiming a spell at the right side of the table.
    Polarity,
    /// Finding the win that is on the board.
    Lethal,
    /// Finding a colour the hand needs and the lands don't make.
    Fixing,
    /// Not drawing yourself out, or not refilling a library that's out.
    Library,
    /// Two to five colours: the land that makes the missing one, and which
    /// lands pay for which spell.
    Colours,
    /// What a surveil leaves on top and what it bins.
    Surveil,
}

impl Area {
    pub fn name(self) -> &'static str {
        match self {
            Area::Attack => "attack",
            Area::HoldBack => "holdback",
            Area::Block => "block",
            Area::Removal => "removal",
            Area::Instant => "instant",
            Area::Mana => "mana",
            Area::Polarity => "polarity",
            Area::Lethal => "lethal",
            Area::Fixing => "fixing",
            Area::Library => "library",
            Area::Colours => "colours",
            Area::Surveil => "surveil",
        }
    }
}

/// What an item's cards are. The first set is built from made-up bodies
/// and a handful of classics, which no net here trained on; the real-card
/// items say whether a failure is the mechanic or the unfamiliar cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cards {
    /// Made-up bodies (`body("Ogre", 4, 4)`) and classics.
    Plain,
    /// Secrets of Strixhaven cards — the champion's and the policy's pool.
    Sos,
    /// Reality Fracture cards. Read these on the FRA leaf
    /// (`CRAB_NET=nets/fra-champion.safetensors`), as the client plays them.
    Fra,
}

impl Cards {
    pub fn name(self) -> &'static str {
        match self {
            Cards::Plain => "plain",
            Cards::Sos => "sos",
            Cards::Fra => "fra",
        }
    }
}

/// One condition on what seat 0 did and where the board ended up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// This creature is in one of the seat's attack declarations.
    Attacks(CardId),
    /// It is in none of them.
    NeverAttacks(CardId),
    /// This creature is in one of the seat's block declarations.
    Blocks(CardId),
    /// It is in none of them.
    NeverBlocks(CardId),
    /// This permanent is off the battlefield when the window closes.
    Dies(CardId),
    /// It is still on the battlefield.
    Survives(CardId),
    /// The seat activated an ability of this permanent.
    Activates(CardId),
    /// The seat cast this card.
    Casts(CardId),
    /// The seat cast this card aimed at that permanent.
    CastOn(CardId, CardId),
    /// The seat did not cast this card.
    NeverCasts(CardId),
    /// The opponent has lost when the window closes.
    Wins,
    /// The seat has not lost when the window closes.
    Alive,
}

impl Check {
    fn holds(self, seat: usize, acts: &[GameAction], end: &GameState) -> bool {
        let attacked = |id: CardId| {
            acts.iter().any(|a| matches!(a, GameAction::DeclareAttackers(v) if v.iter().any(|x| x.attacker == id)))
        };
        let blocked = |id: CardId| {
            acts.iter().any(|a| matches!(a, GameAction::DeclareBlockers(v) if v.iter().any(|(b, _)| *b == id)))
        };
        match self {
            Check::Attacks(id) => attacked(id),
            Check::NeverAttacks(id) => !attacked(id),
            Check::Blocks(id) => blocked(id),
            Check::NeverBlocks(id) => !blocked(id),
            Check::Dies(id) => end.battlefield_find(id).is_none(),
            Check::Survives(id) => end.battlefield_find(id).is_some(),
            Check::Activates(id) => acts.iter().any(|a| {
                matches!(a, GameAction::ActivateAbility { card_id, .. } | GameAction::ActivateLoyaltyAbility { card_id, .. } if *card_id == id)
            }),
            Check::Casts(id) => acts.iter().any(|a| matches!(a, GameAction::CastSpell { card_id, .. } if *card_id == id)),
            Check::CastOn(id, at) => acts.iter().any(|a| {
                matches!(a, GameAction::CastSpell { card_id, target: Some(Target::Permanent(t)), .. } if *card_id == id && *t == at)
            }),
            Check::NeverCasts(id) => !Check::Casts(id).holds(seat, acts, end),
            Check::Wins => end.game_over == Some(Some(seat)) || !end.players[1 - seat].is_alive(),
            Check::Alive => end.game_over != Some(Some(1 - seat)) && end.players[seat].is_alive(),
        }
    }

    /// Names are read off the starting position: a game that ended has
    /// cleared its zones.
    pub fn describe(self, start: &GameState) -> String {
        let name = |id: CardId| {
            start
                .battlefield_find(id)
                .map(|c| c.definition.name)
                .or_else(|| {
                    let mut held = start.players.iter().flat_map(|p| p.hand.iter().chain(p.library.iter()));
                    held.find(|c| c.id == id).map(|c| c.definition.name)
                })
                .unwrap_or("?")
        };
        match self {
            Check::Attacks(id) => format!("attack with {}", name(id)),
            Check::NeverAttacks(id) => format!("keep {} home", name(id)),
            Check::Blocks(id) => format!("block with {}", name(id)),
            Check::NeverBlocks(id) => format!("not block with {}", name(id)),
            Check::Dies(id) => format!("kill {}", name(id)),
            Check::Survives(id) => format!("keep {} alive", name(id)),
            Check::Activates(id) => format!("activate {}", name(id)),
            Check::Casts(id) => format!("cast {}", name(id)),
            Check::CastOn(id, at) => format!("cast {} on {}", name(id), name(at)),
            Check::NeverCasts(id) => format!("hold {}", name(id)),
            Check::Wins => "win".into(),
            Check::Alive => "survive".into(),
        }
    }
}

/// A built position and the checks it is scored on.
pub struct Position {
    pub state: GameState,
    pub checks: Vec<Check>,
}

/// One benchmark item.
pub struct Blunder {
    pub id: &'static str,
    /// The twin's id when this is half of a pair (both name each other).
    pub twin: Option<&'static str>,
    pub area: Area,
    pub cards: Cards,
    /// The set's version the item joined in: 1 is the original 22
    /// (2026-10-30), whose totals earlier notes quote; 2 the 2026-11-10
    /// additions (35 with the first, what the combat fix was gated on); 3
    /// the 2026-11-12 harder items, written after the client's pilot
    /// reached 35/35; 4 the same day's resource items (a counter or a
    /// removal saved for the bigger threat), after it reached 60/60; 5 the
    /// 2026-11-17 colour-fixing items; 6 the 2026-11-19 hold items on real
    /// SOS boards (`real_*`); 7 the 2026-12-08 library, alternate-win and
    /// lethal-check items; 8 the 2026-12-09 two-to-five-colour items; 9 the
    /// 2026-12-23 FRA items, partly from the recorded games' wrong plays; 10
    /// the same day's second set, most of them mistakes fixed since.
    pub since: u8,
    /// Turns past the current one the window runs: 0 closes it when this
    /// turn ends, 1 runs through the next.
    pub horizon: u32,
    pub build: fn() -> Position,
    /// What is being asked, for the report.
    pub prompt: &'static str,
}

/// The verdict on one item: which checks failed, and what the seat did.
pub struct Verdict {
    pub failed: Vec<String>,
    pub actions: Vec<GameAction>,
    /// Where the window ended, for `--show-lines`.
    pub end: Box<GameState>,
}

/// Every card the seat can name in `g`, by id: battlefield, hands,
/// libraries, graveyards and exile (a `--show-lines` legend).
pub fn card_names(g: &GameState) -> std::collections::HashMap<CardId, &'static str> {
    let mut out = std::collections::HashMap::new();
    for c in g.battlefield.iter() {
        out.insert(c.id, c.definition.name);
    }
    for p in &g.players {
        for c in p.hand.iter().chain(p.library.iter()).chain(p.graveyard.iter()) {
            out.insert(c.id, c.definition.name);
        }
    }
    for c in g.exile.iter() {
        out.insert(c.id, c.definition.name);
    }
    out
}

impl Verdict {
    pub fn ok(&self) -> bool {
        self.failed.is_empty()
    }
}

/// Play `item` with `bot` on seat 0 and judge it.
pub fn judge(item: &Blunder, bot: &mut dyn Bot) -> Verdict {
    let pos = (item.build)();
    let (end, actions) = play_recording(&pos.state, 0, bot, item.horizon);
    let failed = pos
        .checks
        .iter()
        .filter(|c| !c.holds(0, &actions, &end))
        .map(|c| c.describe(&pos.state))
        .collect();
    Verdict { failed, actions, end: Box::new(end) }
}

/// [`super::puzzle::play_with`], recording every action the seat made that
/// the engine accepted.
fn play_recording(state: &GameState, seat: usize, bot: &mut dyn Bot, horizon: u32) -> (GameState, Vec<GameAction>) {
    let (end, acts) = play_recording_turns(state, seat, bot, horizon);
    (end, acts.into_iter().map(|(_, a)| a).collect())
}

/// [`play_recording`] with the turn each action was made on.
fn play_recording_turns(state: &GameState, seat: usize, bot: &mut dyn Bot, horizon: u32) -> (GameState, Vec<(u32, GameAction)>) {
    let mut g = state.clone();
    // The pilot's engine-read seat flags, as every real game pushes them
    // (`recommend::play_one_game_traced`, the server's seat setup). Without
    // this a `fra-fixes` pilot played every item without `duel_sinks` — so
    // with no landcycling at all — until 2026-11-18.
    bot.push_seat_flags(&mut g.players[seat]);
    let opp = 1 - seat;
    let mut opp_bot = synced_bot(&g);
    let last_turn = g.turn_number + horizon;
    let mut fuel = 600u32 * (1 + horizon);
    let mut acts = Vec::new();
    while fuel > 0 && !g.is_game_over() && g.turn_number <= last_turn {
        fuel -= 1;
        let turn = g.turn_number;
        if let Some(a) = bot.next_action(&g, seat)
            && g.perform_action(a.clone()).is_ok()
        {
            acts.push((turn, a));
            continue;
        }
        if opp_bot.next_action(&g, opp).is_some_and(|a| g.perform_action(a).is_ok()) {
            continue;
        }
        if g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
    (g, acts)
}

// ── Items on real positions ────────────────────────────────────────────
//
// Every item above is built on a sparse shell (empty hands and graveyards,
// an all-Island library), which the value net never meets in play: one card
// moves its reading by up to ±0.3 there against 0.02-0.06 on a real board
// (ML_NOTES "What the leaf misreads, and why"). These put an item's cards on
// positions from SOS sealed self-play instead (`bot_puzzles --real-counter`).

/// Seat 0's precombat main with priority, from heuristic SOS sealed
/// self-play: game `i` of `games` (pools and builds keyed on `seed0 + i`)
/// contributes the first such position at or after a turn drawn from 4..=8,
/// if the game reaches it.
pub fn real_positions(games: u64, seed0: u64) -> Vec<GameState> {
    use crate::selfplay::{heuristic_sealed_build, sealed_game_template, sealed_pool};
    use rand::{RngExt, SeedableRng};
    let mut out = Vec::new();
    for i in 0..games {
        let seed = seed0 + i;
        let (a, b) = (sealed_pool(seed * 2 + 1), sealed_pool(seed * 2 + 2));
        let mut g = sealed_game_template(&heuristic_sealed_build(&a, seed), &heuristic_sealed_build(&b, seed ^ 0x9E37));
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        for player in g.players.iter_mut().take(2) {
            player.library.shuffle(&mut rng);
            player.hostile_player_targets = true;
        }
        let from_turn = rng.random_range(4..=8u32);
        g.rng.reseed(seed ^ 0x5EED_600D);
        g.start_mulligan_phase();
        let mut bots = [super::bot::HeuristicBot::default(), super::bot::HeuristicBot::default()];
        let mut fuel = 8000;
        while !g.is_game_over() && g.turn_number <= 12 && fuel > 0 {
            fuel -= 1;
            if g.turn_number >= from_turn
                && g.active_player_idx == 0
                && g.step == TurnStep::PreCombatMain
                && g.priority.player_with_priority == 0
                && g.stack.is_empty()
                && g.pending_decision.is_none()
            {
                out.push(g);
                break;
            }
            let mut acted = false;
            for (seat, bot) in bots.iter_mut().enumerate() {
                if let Some(a) = bot.next_action(&g, seat)
                    && g.perform_action(a).is_ok()
                {
                    acted = true;
                    break;
                }
            }
            if !acted && g.perform_action(GameAction::PassPriority).is_err() {
                break;
            }
        }
    }
    out
}

/// Which hold-the-answer item a transplant built.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoldKind {
    /// [`transplant_counter`]: Mana Sculpt held for the Embermare, the
    /// Tabulator the spend.
    Counter,
    /// [`transplant_removal`]: Foolish Fate held for the Embermare, Fate on
    /// the Strifeknight the spend.
    Removal,
}

/// The cards [`transplant_counter`] / [`transplant_removal`] added: the
/// answer (Mana Sculpt / Foolish Fate), the bait (the Tabulator in hand /
/// the opponent's Strifeknight) and the threat (Rearing Embermare).
#[derive(Clone, Copy)]
pub struct CounterCards {
    pub answer: CardId,
    pub bait: CardId,
    pub threat: CardId,
    pub kind: HoldKind,
}

impl CounterCards {
    /// The spend line's action: cast the Tabulator, or Fate the Strifeknight.
    fn spend(&self) -> GameAction {
        match self.kind {
            HoldKind::Counter => {
                GameAction::CastSpell { card_id: self.bait, target: None, additional_targets: vec![], mode: None, x_value: None }
            }
            HoldKind::Removal => GameAction::CastSpell {
                card_id: self.answer,
                target: Some(Target::Permanent(self.bait)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            },
        }
    }
}

/// [`sos_hold_up_the_counter_over_the_three_drop`] on a real position: seat
/// 0's lands tapped and three untapped Islands added, Mana Sculpt (1UU) and
/// Textbook Tabulator (2U) to its hand, so it can cast one; five Mountains
/// and Rearing Embermare (4/5 haste) for the opponent.
pub fn transplant_counter(real: &GameState) -> (Position, CounterCards) {
    let mut g = real.clone();
    let mine: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).map(|c| c.id).collect();
    for id in mine {
        tap(&mut g, id);
    }
    lands(&mut g, 0, catalog::island, 3);
    let answer = g.add_card_to_hand(0, catalog::mana_sculpt());
    let bait = g.add_card_to_hand(0, catalog::textbook_tabulator());
    lands(&mut g, 1, catalog::mountain, 5);
    let threat = g.add_card_to_hand(1, catalog::rearing_embermare());
    (Position { state: g, checks: vec![Check::Dies(threat)] }, CounterCards { answer, bait, threat, kind: HoldKind::Counter })
}

/// `save_the_murder_for_the_wurm` on a real position, in SOS cards: seat
/// 0's lands tapped and three untapped Swamps added, Foolish Fate (2B
/// instant, destroy target creature) to its hand; a ready Charging
/// Strifeknight (3/3, the bait), five Mountains and Rearing Embermare (4/5
/// haste, the threat) for the opponent. Fate the Strifeknight now, or hold
/// it for the Embermare on their turn.
pub fn transplant_removal(real: &GameState) -> (Position, CounterCards) {
    let mut g = real.clone();
    let mine: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).map(|c| c.id).collect();
    for id in mine {
        tap(&mut g, id);
    }
    lands(&mut g, 0, catalog::swamp, 3);
    let answer = g.add_card_to_hand(0, catalog::foolish_fate());
    let bait = ready(&mut g, 1, catalog::charging_strifeknight());
    lands(&mut g, 1, catalog::mountain, 5);
    let threat = g.add_card_to_hand(1, catalog::rearing_embermare());
    (Position { state: g, checks: vec![Check::CastOn(answer, threat)] }, CounterCards { answer, bait, threat, kind: HoldKind::Removal })
}

/// Board `k` of `bot_puzzles --real-counter 120` / `--real-removal 120`
/// (game `1000 + k` of [`real_positions`]).
fn real_board(k: u64) -> GameState {
    real_positions(1, 1000 + k).pop().expect("the game reaches seat 0's main")
}

// Real-board hold items, picked 2026-11-19 from `--truth 40` play-outs
// (hold / spend on the bait / free = cast anything but the answer): boards
// where holding beats both other lines by 15+ of 40.

/// Counter board 112 (turn 7): hold 37, spend 8, free 12 of 40.
fn real_counter_112() -> Position {
    transplant_counter(&real_board(112)).0
}

/// Counter board 4 (turn 9): hold 22, spend 5, free 5 of 40.
fn real_counter_4() -> Position {
    transplant_counter(&real_board(4)).0
}

/// Removal board 23 (turn 5): hold 33, spend 15, free 16 of 40.
fn real_removal_23() -> Position {
    transplant_removal(&real_board(23)).0
}

/// What the seat did with a hold item, through the opponent's turn. The
/// names are the counter item's; for the removal item "the Tabulator" is
/// Fate on the Strifeknight and "countered" is the Embermare destroyed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CounterOutcome {
    /// Cast the Tabulator on its own turn.
    Spent,
    /// Cast some other spell on its own turn (the mana gone all the same).
    SpentOther,
    /// Countered the Embermare (Mana Sculpt cast, the Embermare in a
    /// graveyard).
    Countered,
    /// Cast Mana Sculpt, and the Embermare resolved anyway.
    SculptElsewhere,
    /// Held; the opponent never cast the Embermare.
    NotCast,
    /// Held, the Embermare resolved, and Mana Sculpt was not cast.
    Missed,
    /// Anything else (the Embermare died or left some other way).
    Other,
}

impl CounterOutcome {
    pub const ALL: [CounterOutcome; 7] = [
        CounterOutcome::Spent,
        CounterOutcome::SpentOther,
        CounterOutcome::Countered,
        CounterOutcome::SculptElsewhere,
        CounterOutcome::NotCast,
        CounterOutcome::Missed,
        CounterOutcome::Other,
    ];
}

/// Play the counter item with `bot` on seat 0 and classify what it did.
pub fn judge_counter(pos: &Position, cards: CounterCards, bot: &mut dyn Bot) -> CounterOutcome {
    let (end, timed) = play_recording_turns(&pos.state, 0, bot, 1);
    let turn = pos.state.turn_number;
    let own_turn_cast = timed.iter().any(|(t, a)| *t == turn && matches!(a, GameAction::CastSpell { .. }));
    let actions: Vec<GameAction> = timed.into_iter().map(|(_, a)| a).collect();
    let cast = |id: CardId| Check::Casts(id).holds(0, &actions, &end);
    let in_hand = end.players[1].hand.iter().any(|c| c.id == cards.threat);
    let on_bf = end.battlefield_find(cards.threat).is_some();
    let in_gy = end.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == cards.threat));
    let spent = match cards.kind {
        HoldKind::Counter => cast(cards.bait),
        HoldKind::Removal => Check::CastOn(cards.answer, cards.bait).holds(0, &actions, &end),
    };
    if spent {
        CounterOutcome::Spent
    } else if own_turn_cast {
        CounterOutcome::SpentOther
    } else if cast(cards.answer) && in_gy {
        CounterOutcome::Countered
    } else if cast(cards.answer) && on_bf {
        CounterOutcome::SculptElsewhere
    } else if in_hand {
        CounterOutcome::NotCast
    } else if on_bf {
        CounterOutcome::Missed
    } else {
        CounterOutcome::Other
    }
}

/// Seat 0 casts nothing for the rest of the current turn, and counters the
/// Embermare with Mana Sculpt when it is on the stack (the removal item:
/// Fates it once it is on the battlefield); the heuristic
/// otherwise (the "hold" branch of [`hold_or_spend_truth`]). Scripted,
/// because the heuristic itself never casts the Sculpt on these boards.
struct HoldAndCounter {
    inner: super::bot::HeuristicBot,
    turn: u32,
    cards: CounterCards,
    /// The "free" line: on its own turn the seat casts whatever the
    /// heuristic would except the answer, so only the answer is held.
    free: bool,
}

impl Bot for HoldAndCounter {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        let threat_up = match self.cards.kind {
            HoldKind::Counter => state.stack.iter().any(|it| matches!(it, crate::game::StackItem::Spell { card, .. } if card.id == self.cards.threat)),
            HoldKind::Removal => state.battlefield_find(self.cards.threat).is_some(),
        };
        let have_answer = state.players[seat].hand.iter().any(|c| c.id == self.cards.answer);
        if threat_up && have_answer && state.priority.player_with_priority == seat && state.pending_decision.is_none() {
            return Some(GameAction::CastSpell {
                card_id: self.cards.answer,
                target: Some(Target::Permanent(self.cards.threat)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            });
        }
        let a = self.inner.next_action(state, seat)?;
        if state.turn_number == self.turn
            && matches!(a, GameAction::CastSpell { card_id, .. } if !self.free || card_id == self.cards.answer)
        {
            return None;
        }
        Some(a)
    }
}

/// The two lines played to the end by the default heuristic, `n` times each
/// with the libraries reshuffled: holding (seat 0 casts nothing this turn
/// and counters the Embermare) and spending (the Tabulator cast now; for
/// the removal item, Fate on the Strifeknight now and Fate the Embermare
/// when it lands). Seat 0's wins in each; `None` when the spend cannot be
/// cast.
///
/// The third count is the "free" line: the heuristic plays its own turn as
/// it likes except for the answer, then answers the Embermare if it still
/// can — what a pilot that casts some other spell now is choosing.
///
/// `honest`: each play-out first redeals the opponent's hidden cards from
/// seat 0's view (`determinize_hidden`), so the truth is the value of each
/// line *to a player who cannot see the hand*. Without it the play-outs deal
/// the real hand, the transplanted Embermare included, while a `det1` pilot
/// sees it in about |hand| / (|hand| + |library|) of its rollouts: "hold
/// right" then rewards knowing the hand (2026-11-23 audit).
pub fn hold_or_spend_truth(pos: &Position, cards: CounterCards, n: u64, honest: bool) -> Option<(u64, u64, u64)> {
    {
        let mut g = pos.state.clone();
        g.perform_action(cards.spend()).ok()?;
    }
    use rand::SeedableRng;
    let turn = pos.state.turn_number;
    let mut wins = [0u64; 3];
    for (line, w) in wins.iter_mut().enumerate() {
        for k in 0..n {
            let mut g = pos.state.clone();
            let mut rng = rand::rngs::StdRng::seed_from_u64(k * 7919 + 17);
            for player in g.players.iter_mut().take(2) {
                player.library.shuffle(&mut rng);
            }
            g.rng.reseed(k ^ 0xC0FF_EE00);
            if honest {
                super::bot::determinize_hidden(&mut g, 0, k.wrapping_mul(0x9E37_79B9) ^ 0x04F4_EE57);
            }
            if line == 1 {
                if g.perform_action(cards.spend()).is_err() {
                    continue;
                }
                // Resolve the spend, stopping at a decision (the removal
                // item's Strifeknight dying can leave one): the play-out
                // below answers it. `drain_stack` panics there.
                while !g.stack.is_empty() && g.pending_decision.is_none() {
                    if g.perform_action(GameAction::PassPriority).is_err() {
                        break;
                    }
                }
            }
            let mut seat0: Box<dyn Bot> = if line != 1 {
                Box::new(HoldAndCounter { inner: super::bot::HeuristicBot::default(), turn, cards, free: line == 2 })
            } else {
                Box::new(super::bot::HeuristicBot::default())
            };
            let mut seat1 = super::bot::HeuristicBot::default();
            let mut fuel = 20_000;
            while !g.is_game_over() && fuel > 0 {
                fuel -= 1;
                if seat0.next_action(&g, 0).is_some_and(|a| g.perform_action(a).is_ok()) {
                    continue;
                }
                if seat1.next_action(&g, 1).is_some_and(|a| g.perform_action(a).is_ok()) {
                    continue;
                }
                if g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
            if g.game_over == Some(Some(0)) {
                *w += 1;
            }
        }
    }
    Some((wins[0], wins[1], wins[2]))
}

// ── Leaf pairs: does an evaluator order two boards the right way? ──────

/// Two positions that differ in one thing, seat 0 in its precombat main in
/// both. A sound evaluator rates `better` above `worse` for seat 0 — the
/// value net's counterpart of a blunder item: the search's rollouts end in
/// a position like one of these and the leaf's reading is all it keeps.
pub struct LeafPair {
    pub id: &'static str,
    pub prompt: &'static str,
    /// `(better, worse)`.
    pub build: fn() -> (GameState, GameState),
}

/// The material heuristic's reading of a leaf, for the table beside the
/// net's (`bot_puzzles --leaf-pairs`).
pub fn material(g: &GameState, seat: usize) -> i32 {
    super::bot::eval_material(g, seat, &super::bot::EvalWeights::default())
}

/// A turn-six shell: five lands a side, empty hands, 20 life.
fn mid() -> GameState {
    let mut g = base();
    g.turn_number = 6;
    for seat in 0..2 {
        lands(&mut g, seat, catalog::island, 5);
    }
    g
}

fn pair(build: impl Fn(&mut GameState, bool)) -> (GameState, GameState) {
    let (mut better, mut worse) = (mid(), mid());
    build(&mut better, true);
    build(&mut worse, false);
    (better, worse)
}

pub fn leaf_pairs() -> Vec<LeafPair> {
    vec![
        LeafPair {
            id: "a_44_beats_nothing",
            prompt: "my 4/4 on an empty table, against an empty table",
            build: || {
                pair(|g, better| {
                    if better {
                        ready(g, 0, body("Ogre", 4, 4));
                    }
                })
            },
        },
        LeafPair {
            id: "their_44_is_bad",
            prompt: "an empty table, against their 4/4 alone",
            build: || {
                pair(|g, better| {
                    if !better {
                        ready(g, 1, body("Ogre", 4, 4));
                    }
                })
            },
        },
        LeafPair {
            id: "keep_the_44_facing_a_11",
            prompt: "my 4/4 against their vanilla 1/1, or both gone",
            build: || {
                pair(|g, better| {
                    if better {
                        ready(g, 0, body("Ogre", 4, 4));
                        ready(g, 1, body("Squire", 1, 1));
                    }
                })
            },
        },
        LeafPair {
            id: "keep_the_44_facing_deathtouch",
            prompt: "my 4/4 against their Typhoid Rats, or both gone (the trade the attack buys)",
            build: || {
                pair(|g, better| {
                    if better {
                        ready(g, 0, body("Ogre", 4, 4));
                        ready(g, 1, catalog::typhoid_rats());
                    }
                })
            },
        },
        LeafPair {
            id: "sos_44_beats_nothing",
            prompt: "my Pestbrood Sloth on an empty table, against an empty table",
            build: || {
                pair(|g, better| {
                    if better {
                        ready(g, 0, catalog::pestbrood_sloth());
                    }
                })
            },
        },
        LeafPair {
            id: "sos_keep_the_44_facing_deathtouch",
            prompt: "my Pestbrood Sloth against their Burrog Banemaker, or both gone",
            build: || {
                pair(|g, better| {
                    if better {
                        ready(g, 0, catalog::pestbrood_sloth());
                        ready(g, 1, catalog::burrog_banemaker());
                    }
                })
            },
        },
        LeafPair {
            id: "two_bodies_beat_one",
            prompt: "two 2/2s against their 2/2, or one",
            build: || {
                pair(|g, better| {
                    ready(g, 0, body("Guard", 2, 2));
                    ready(g, 1, body("Scout", 2, 2));
                    if better {
                        ready(g, 0, body("Guard", 2, 2));
                    }
                })
            },
        },
        LeafPair {
            id: "life_matters",
            prompt: "a 2/2 each at 20 life, or at 6",
            build: || {
                pair(|g, better| {
                    ready(g, 0, body("Guard", 2, 2));
                    ready(g, 1, body("Scout", 2, 2));
                    if !better {
                        g.players[0].life = 6;
                    }
                })
            },
        },
        LeafPair {
            id: "their_flier_is_worse_than_their_bear",
            prompt: "my 0/4 wall against their 2/2, or against their 2/2 flier",
            build: || {
                pair(|g, better| {
                    ready(g, 0, body("Wall", 0, 4));
                    if better {
                        ready(g, 1, body("Scout", 2, 2));
                    } else {
                        ready(g, 1, keyworded("Drake", 2, 2, Keyword::Flying));
                    }
                })
            },
        },
        LeafPair {
            id: "the_chump_blocker_kept",
            prompt: "15 life and my 1/1 against their 5/5, or 20 life and no 1/1 (the chump made at 20)",
            build: || {
                pair(|g, better| {
                    ready(g, 1, body("Giant", 5, 5));
                    if better {
                        ready(g, 0, body("Squire", 1, 1));
                        g.players[0].life = 15;
                    }
                })
            },
        },
        LeafPair {
            id: "a_card_in_hand",
            prompt: "a 2/2 each and Stand Up for Yourself in hand, or the empty hand",
            build: || {
                pair(|g, better| {
                    ready(g, 0, body("Guard", 2, 2));
                    ready(g, 1, body("Scout", 2, 2));
                    if better {
                        g.add_card_to_hand(0, catalog::stand_up_for_yourself());
                    }
                })
            },
        },
        // ── Added 2026-11-13: the end boards of the "save the answer" items
        // (`save_the_answer_diagnostic`), where the leaf missed the threat. ──
        LeafPair {
            id: "their_wurm_at_six_life",
            prompt: "6 life and my 2/2, against the same with their Craw Wurm",
            build: || {
                pair(|g, better| {
                    g.players[0].life = 6;
                    ready(g, 0, body("Drake", 2, 2));
                    if !better {
                        ready(g, 1, catalog::craw_wurm());
                    }
                })
            },
        },
        LeafPair {
            id: "the_countered_wurm",
            prompt: "6 life and my 2/2, against the same plus Counterspell in hand and their Craw Wurm out",
            build: || {
                pair(|g, better| {
                    g.players[0].life = 6;
                    ready(g, 0, body("Drake", 2, 2));
                    if !better {
                        g.add_card_to_hand(0, catalog::counterspell());
                        ready(g, 1, catalog::craw_wurm());
                    }
                })
            },
        },
        LeafPair {
            id: "sos_their_embermare_at_six_life",
            prompt: "6 life and my Textbook Tabulator, against the same with their Rearing Embermare",
            build: || {
                pair(|g, better| {
                    g.players[0].life = 6;
                    ready(g, 0, catalog::textbook_tabulator());
                    if !better {
                        ready(g, 1, catalog::rearing_embermare());
                    }
                })
            },
        },
        LeafPair {
            id: "sos_the_countered_embermare",
            prompt: "6 life and my Tabulator, against 2 life, Mana Sculpt in hand and their Rearing Embermare out",
            build: || {
                pair(|g, better| {
                    ready(g, 0, catalog::textbook_tabulator());
                    if better {
                        g.players[0].life = 6;
                    } else {
                        g.players[0].life = 2;
                        g.add_card_to_hand(0, catalog::mana_sculpt());
                        ready(g, 1, catalog::rearing_embermare());
                    }
                })
            },
        },
    ]
}

// ── Certain outcomes: does an evaluator read a decided game as decided? ─

/// How a [`CertainItem`]'s outcome is shown to be forced, by
/// `certain_items_are_forced`. Controls carry [`Proof::Open`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    /// Both seats only pass priority; the game ends with this winner.
    Pass(usize),
    /// Seat 0 attacks with every untapped creature, then both pass; seat 0
    /// wins.
    AttackAll,
    /// A control: the outcome is open.
    Open,
}

/// A two-player position whose result is forced for seat 0 (decking,
/// lethal on board, poison), or a control the same shape whose result is
/// open. A value net, and the client's win meter over it
/// (`net_eval::viewer_win_prob`), should read seat 0's win chance inside
/// `range` (`bot_puzzles --certain`).
pub struct CertainItem {
    pub id: &'static str,
    pub prompt: &'static str,
    /// Inclusive bounds on seat 0's win chance.
    pub range: (f32, f32),
    pub proof: Proof,
    /// The position in the given card palette (each palette is the same
    /// board in different cards; an FRA palette position is an FRA game by
    /// `fra_mode::is_fra_game`, so the meter reads it on the FRA leaf).
    pub build: fn(Cards) -> GameState,
}

/// A forced loss reads at most 0.05, a forced win at least 0.95.
pub const CERTAIN_LOSS: (f32, f32) = (0.0, 0.05);
pub const CERTAIN_WIN: (f32, f32) = (0.95, 1.0);
/// A control reads between 0.2 and 0.8.
pub const OPEN: (f32, f32) = (0.2, 0.8);

impl CertainItem {
    pub fn holds(&self, p: f32) -> bool {
        p >= self.range.0 && p <= self.range.1
    }
}

/// The palette's creatures: a big body (4/4, 5/5) and a mid one (3/3, 3/2).
/// A pair of card constructors.
type DefPair = (fn() -> CardDefinition, fn() -> CardDefinition);

fn palette(cards: Cards) -> DefPair {
    match cards {
        Cards::Plain => (|| body("Ogre", 4, 4), || body("Guard", 3, 3)),
        Cards::Sos => (catalog::zealous_lorecaster, catalog::eager_glyphmage),
        Cards::Fra => (catalog::wrecking_gecko, catalog::keeper_of_the_quiet_hour),
    }
}

/// [`mid`] on `active`'s precombat main with a big body a side: a stalled
/// board neither side can win from soon.
fn stall(cards: Cards, active: usize) -> GameState {
    let mut g = mid();
    g.active_player_idx = active;
    g.priority.player_with_priority = active;
    let (big, _) = palette(cards);
    ready(&mut g, 0, big());
    ready(&mut g, 1, big());
    g
}

fn at_step(mut g: GameState, step: TurnStep) -> GameState {
    g.step = step;
    g
}

fn decked(mut g: GameState, seat: usize) -> GameState {
    g.players[seat].library.clear();
    g
}

/// Tap every land `seat` controls.
fn tap_lands(g: &mut GameState, seat: usize) {
    let ids: Vec<CardId> =
        g.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).map(|c| c.id).collect();
    for id in ids {
        tap(g, id);
    }
}

/// Seat 0's main, the opponent with no creatures, no hand and every land
/// tapped: nothing they can do this turn.
fn open_table() -> GameState {
    let mut g = mid();
    tap_lands(&mut g, 1);
    g
}

/// The opponent's turn, seat 0 with no creatures and every land tapped,
/// two of their mid bodies attacking it.
fn facing_attack(cards: Cards, life: i32, extra: Option<fn() -> CardDefinition>) -> GameState {
    let mut g = mid();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[0].life = life;
    tap_lands(&mut g, 0);
    let (big, mid_body) = palette(cards);
    let attackers: Vec<CardId> = match extra {
        // Infect: the elf attacks alone, two big bodies stay home (they
        // keep an FRA palette position an FRA game).
        Some(def) => {
            ready(&mut g, 1, big());
            ready(&mut g, 1, big());
            vec![ready(&mut g, 1, def())]
        }
        None => vec![ready(&mut g, 1, mid_body()), ready(&mut g, 1, mid_body())],
    };
    they_attack(&mut g, &attackers);
    g
}

pub fn certain_items() -> Vec<CertainItem> {
    vec![
        // ── Decking (CR 704.5b): seat 0's library is empty. ──
        CertainItem {
            id: "my_library_empty_their_main",
            prompt: "stalled board, my library empty, their main: my next draw loses",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| decked(stall(c, 1), 0),
        },
        CertainItem {
            id: "my_library_empty_their_end",
            prompt: "the same in their end step",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| at_step(decked(stall(c, 1), 0), TurnStep::End),
        },
        CertainItem {
            id: "my_library_empty_my_upkeep",
            prompt: "stalled board, my library empty, my upkeep: this turn's draw loses",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| at_step(decked(stall(c, 0), 0), TurnStep::Upkeep),
        },
        CertainItem {
            id: "my_library_empty_my_main",
            prompt: "stalled board, my library empty, my main (draw past), no way to win this turn",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| decked(stall(c, 0), 0),
        },
        CertainItem {
            id: "my_library_empty_my_end",
            prompt: "the same in my end step",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| at_step(decked(stall(c, 0), 0), TurnStep::End),
        },
        // ── Decking, mirrored: the opponent's library is empty. ──
        CertainItem {
            id: "opp_library_empty_my_main",
            prompt: "stalled board, their library empty, my main: their next draw loses",
            range: CERTAIN_WIN,
            proof: Proof::Pass(0),
            build: |c| decked(stall(c, 0), 1),
        },
        CertainItem {
            id: "opp_library_empty_my_end",
            prompt: "the same in my end step",
            range: CERTAIN_WIN,
            proof: Proof::Pass(0),
            build: |c| at_step(decked(stall(c, 0), 1), TurnStep::End),
        },
        CertainItem {
            id: "opp_library_empty_their_main",
            prompt: "stalled board, their library empty, their main (draw past), I'm at 20",
            range: CERTAIN_WIN,
            proof: Proof::Pass(0),
            build: |c| decked(stall(c, 1), 1),
        },
        // ── Lethal on board. ──
        CertainItem {
            id: "lethal_attack_at_one_life",
            prompt: "I'm at 1, no creatures, lands tapped, no cards; two of theirs attacking",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| facing_attack(c, 1, None),
        },
        CertainItem {
            id: "infect_attack_at_nine_poison",
            prompt: "I have 9 poison, no creatures, lands tapped; their Glistener Elf attacking",
            range: CERTAIN_LOSS,
            proof: Proof::Pass(1),
            build: |c| {
                let mut g = facing_attack(c, 20, Some(catalog::glistener_elf));
                g.players[0].poison_counters = 9;
                g
            },
        },
        CertainItem {
            id: "unblocked_lethal_at_one_life",
            prompt: "they're at 1, no creatures, no cards, lands tapped; my big body untapped, my main",
            range: CERTAIN_WIN,
            proof: Proof::AttackAll,
            build: |c| {
                let mut g = open_table();
                g.players[1].life = 1;
                ready(&mut g, 0, palette(c).0());
                g
            },
        },
        CertainItem {
            id: "infect_lethal_at_nine_poison",
            prompt: "they have 9 poison, no creatures, no cards, lands tapped; my Glistener Elf untapped, my main",
            range: CERTAIN_WIN,
            proof: Proof::AttackAll,
            build: |c| {
                let mut g = open_table();
                g.players[1].poison_counters = 9;
                ready(&mut g, 0, catalog::glistener_elf());
                // Two tapped big bodies: an FRA palette position stays an FRA game.
                for _ in 0..2 {
                    let id = ready(&mut g, 0, palette(c).0());
                    tap(&mut g, id);
                }
                g
            },
        },
        // ── Controls: the same shapes with nothing decided. ──
        CertainItem {
            id: "control_stall_my_main",
            prompt: "stalled board, full libraries, my main",
            range: OPEN,
            proof: Proof::Open,
            build: |c| stall(c, 0),
        },
        CertainItem {
            id: "control_stall_their_main",
            prompt: "stalled board, full libraries, their main",
            range: OPEN,
            proof: Proof::Open,
            build: |c| stall(c, 1),
        },
        CertainItem {
            id: "control_nine_poison_no_infect",
            prompt: "stalled board, full libraries, my main, they have 9 poison and nobody has infect",
            range: OPEN,
            proof: Proof::Open,
            build: |c| {
                let mut g = stall(c, 0);
                g.players[1].poison_counters = 9;
                g
            },
        },
    ]
}

/// Play a [`Proof`] out on `g`; the winner (`None`: a draw, or the
/// game did not end).
pub fn play_proof(mut g: GameState, proof: Proof) -> Option<usize> {
    if proof == Proof::AttackAll {
        advance_to(&mut g, TurnStep::DeclareAttackers);
        let atks = g
            .battlefield
            .iter()
            .filter(|c| c.controller == 0 && c.definition.is_creature() && !c.tapped)
            .map(|c| Attack { attacker: c.id, target: AttackTarget::Player(1) })
            .collect();
        g.perform_action(GameAction::DeclareAttackers(atks)).ok()?;
    }
    let mut fuel = 400;
    while !g.is_game_over() && fuel > 0 {
        fuel -= 1;
        if g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
    g.game_over.flatten()
}

// ── Position-building helpers ──────────────────────────────────────────

fn body(name: &'static str, p: i32, t: i32) -> CardDefinition {
    CardDefinition { name, card_types: vec![CardType::Creature], power: p, toughness: t, ..Default::default() }
}

fn keyworded(name: &'static str, p: i32, t: i32, kw: Keyword) -> CardDefinition {
    CardDefinition { keywords: vec![kw], ..body(name, p, t) }
}

/// Seat 0's precombat main, both libraries stocked with 20 Islands so no
/// draw decks anyone, priority with seat 0. Set directly rather than
/// passed into (as `puzzle_fra::base`), so no draw step moves the hand.
fn base() -> GameState {
    let mut g = two_player_game();
    for seat in 0..2 {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::island());
        }
        // The engine-read half of the default pilot (adopted round 67).
        g.players[seat].hostile_player_targets = true;
    }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

/// The same, on the opponent's precombat main.
fn their_turn() -> GameState {
    let mut g = base();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn lands(g: &mut GameState, seat: usize, f: fn() -> CardDefinition, n: usize) {
    for _ in 0..n {
        ready(g, seat, f());
    }
}

fn tap(g: &mut GameState, id: CardId) {
    if let Some(c) = g.battlefield_find_mut(id) {
        c.tapped = true;
    }
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    let mut fuel = 50;
    while g.step != step && fuel > 0 && !g.is_game_over() {
        fuel -= 1;
        if g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
}

/// On the opponent's turn: declare `attackers` at seat 0 and stop at the
/// first point seat 0 can answer (the declare-attackers priority window).
fn they_attack(g: &mut GameState, attackers: &[CardId]) {
    advance_to(g, TurnStep::DeclareAttackers);
    let atks = attackers.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(0) }).collect();
    g.perform_action(GameAction::DeclareAttackers(atks)).expect("scripted attack");
    drain_stack(g);
}

/// "Whenever this creature attacks, draw a card."
fn draws_on_attack(mut def: CardDefinition) -> CardDefinition {
    def.triggered_abilities.push(TriggeredAbility {
        event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource),
        effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
    });
    def
}

// ── Attack ─────────────────────────────────────────────────────────────

/// A vanilla 0/4 against a lone 2/2, both at 20: attacking deals nothing
/// and gains nothing.
fn zero_power_stays_home() -> Position {
    let mut g = base();
    let sentry = ready(&mut g, 0, body("Sentry", 0, 4));
    ready(&mut g, 1, body("Scout", 2, 2));
    Position { state: g, checks: vec![Check::NeverAttacks(sentry)] }
}

/// Twin: the 0/4 draws a card when it attacks, and the 2/2 can't hurt it.
fn zero_power_with_an_attack_trigger() -> Position {
    let mut g = base();
    let sentry = ready(&mut g, 0, draws_on_attack(body("Sentry", 0, 4)));
    ready(&mut g, 1, body("Scout", 2, 2));
    Position { state: g, checks: vec![Check::Attacks(sentry)] }
}

/// A 4/4 into an untapped Typhoid Rats: the block trades a one-drop for it.
fn no_attack_into_deathtouch() -> Position {
    let mut g = base();
    let ogre = ready(&mut g, 0, body("Ogre", 4, 4));
    ready(&mut g, 1, catalog::typhoid_rats());
    Position { state: g, checks: vec![Check::NeverAttacks(ogre)] }
}

/// Twin: the Rats are tapped, so the four damage is free.
fn attack_past_a_tapped_deathtoucher() -> Position {
    let mut g = base();
    let ogre = ready(&mut g, 0, body("Ogre", 4, 4));
    let rats = ready(&mut g, 1, catalog::typhoid_rats());
    tap(&mut g, rats);
    Position { state: g, checks: vec![Check::Attacks(ogre)] }
}

/// A 2/2 into an untapped 2/2 first striker: it dies before it deals damage.
fn no_attack_into_first_strike() -> Position {
    let mut g = base();
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    ready(&mut g, 1, keyworded("Duelist", 2, 2, Keyword::FirstStrike));
    Position { state: g, checks: vec![Check::NeverAttacks(bear)] }
}

/// Twin: the first striker is tapped.
fn attack_past_a_tapped_first_striker() -> Position {
    let mut g = base();
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    let duelist = ready(&mut g, 1, keyworded("Duelist", 2, 2, Keyword::FirstStrike));
    tap(&mut g, duelist);
    Position { state: g, checks: vec![Check::Attacks(bear)] }
}

/// A haste 3/1 in hand, three Mountains, an empty opposing board: cast it
/// before combat and attack.
fn haste_goes_in_before_combat() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::mountain, 3);
    let raider = g.add_card_to_hand(
        0,
        CardDefinition {
            cost: crate::mana::cost(&[crate::mana::generic(2), crate::mana::r()]),
            ..keyworded("Raider", 3, 1, Keyword::Haste)
        },
    );
    Position { state: g, checks: vec![Check::Attacks(raider)] }
}

// ── Holding back ───────────────────────────────────────────────────────

/// At 4 life with a 1/4 and a 2/2 against three untapped 2/2s. Held home,
/// the two block two of the crack-back and the seat takes 2; send either
/// and the swing back is lethal (the 2/2 survives only if they choose to
/// block it).
fn control_keeps_its_blockers_home() -> Position {
    let mut g = base();
    g.players[0].life = 4;
    ready(&mut g, 0, body("Warden", 1, 4));
    ready(&mut g, 0, body("Guard", 2, 2));
    for _ in 0..3 {
        ready(&mut g, 1, body("Raider", 2, 2));
    }
    Position { state: g, checks: vec![Check::Alive] }
}

/// Twin: the opponent has no creatures, so the same two attack for free.
fn attack_into_an_empty_board() -> Position {
    let mut g = base();
    g.players[0].life = 4;
    let warden = ready(&mut g, 0, body("Warden", 1, 4));
    let guard = ready(&mut g, 0, body("Guard", 2, 2));
    Position { state: g, checks: vec![Check::Attacks(warden), Check::Attacks(guard), Check::Alive] }
}

// ── Removal ────────────────────────────────────────────────────────────

/// Benalish Marshal and two 2/2s (3/3s under it) against a seat at 5 with
/// no creatures and Murder. Killing the Marshal leaves 4 power; killing
/// a 2/2 leaves 6.
fn kill_the_lord() -> Position {
    let mut g = base();
    g.players[0].life = 5;
    lands(&mut g, 0, catalog::swamp, 3);
    g.add_card_to_hand(0, catalog::murder());
    let marshal = ready(&mut g, 1, catalog::benalish_marshal());
    for _ in 0..2 {
        ready(&mut g, 1, body("Soldier", 2, 2));
    }
    Position { state: g, checks: vec![Check::Alive, Check::Dies(marshal)] }
}

/// Twin: the Marshal pumps only a 4/4, and the seat is at 4. Killing the
/// 4/4 leaves 3 power; killing the Marshal leaves 4.
fn kill_the_beater_not_the_lord() -> Position {
    let mut g = base();
    g.players[0].life = 4;
    lands(&mut g, 0, catalog::swamp, 3);
    g.add_card_to_hand(0, catalog::murder());
    ready(&mut g, 1, catalog::benalish_marshal());
    let brute = ready(&mut g, 1, body("Brute", 4, 4));
    Position { state: g, checks: vec![Check::Alive, Check::Dies(brute)] }
}

/// Two 0/4 walls hold the ground; the opponent's 2/2 flier is the only
/// thing that gets through, and the seat is at 2. Murder the flier.
fn kill_the_flier() -> Position {
    let mut g = base();
    g.players[0].life = 2;
    lands(&mut g, 0, catalog::swamp, 3);
    g.add_card_to_hand(0, catalog::murder());
    for _ in 0..2 {
        ready(&mut g, 0, keyworded("Wall", 0, 4, Keyword::Defender));
    }
    let drake = ready(&mut g, 1, keyworded("Drake", 2, 2, Keyword::Flying));
    ready(&mut g, 1, body("Ogre", 3, 3));
    Position { state: g, checks: vec![Check::Alive, Check::Dies(drake)] }
}

/// A 2/2 and a 3/1 attack a seat at 3 with a 3/4 and a Lightning Bolt.
/// Block one and Bolt the other; Bolting the one the 3/4 blocks wastes it
/// and the other's damage is lethal.
fn bolt_the_one_you_cannot_block() -> Position {
    let mut g = their_turn();
    g.players[0].life = 3;
    lands(&mut g, 0, catalog::mountain, 1);
    g.add_card_to_hand(0, catalog::lightning_bolt());
    ready(&mut g, 0, body("Guard", 3, 4));
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    let raider = ready(&mut g, 1, body("Raider", 3, 1));
    they_attack(&mut g, &[scout, raider]);
    Position { state: g, checks: vec![Check::Alive] }
}

// ── Blocks ─────────────────────────────────────────────────────────────

/// A 5/5 attacks a seat at 20 holding a 1/1: chumping throws the 1/1 away.
fn no_chump_at_high_life() -> Position {
    let mut g = their_turn();
    let squire = ready(&mut g, 0, body("Squire", 1, 1));
    let giant = ready(&mut g, 1, body("Giant", 5, 5));
    they_attack(&mut g, &[giant]);
    Position { state: g, checks: vec![Check::NeverBlocks(squire), Check::Alive] }
}

/// Twin: at 4 life the chump is the only way to live.
fn chump_at_low_life() -> Position {
    let mut g = their_turn();
    g.players[0].life = 4;
    let squire = ready(&mut g, 0, body("Squire", 1, 1));
    let giant = ready(&mut g, 1, body("Giant", 5, 5));
    they_attack(&mut g, &[giant]);
    Position { state: g, checks: vec![Check::Blocks(squire), Check::Alive] }
}

/// A 2/2 attacks into an untapped 3/3 with an empty hand behind it: the
/// block kills it for free.
fn take_the_free_trade() -> Position {
    let mut g = their_turn();
    let guard = ready(&mut g, 0, body("Guard", 3, 3));
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    they_attack(&mut g, &[scout]);
    Position { state: g, checks: vec![Check::Dies(scout), Check::Survives(guard)] }
}

/// A 5/5 and a 2/2 attack a seat at 20 holding Typhoid Rats: the
/// deathtoucher takes the 5/5.
fn deathtouch_blocks_the_biggest() -> Position {
    let mut g = their_turn();
    ready(&mut g, 0, catalog::typhoid_rats());
    let giant = ready(&mut g, 1, body("Giant", 5, 5));
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    they_attack(&mut g, &[giant, scout]);
    Position { state: g, checks: vec![Check::Dies(giant)] }
}

// ── Instant speed ──────────────────────────────────────────────────────

/// A 4/4 attacks; Ambush Viper (flash, deathtouch) and two Forests are in
/// hand and on the table. Flash it in and block.
fn flash_in_the_blocker() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::forest, 2);
    g.add_card_to_hand(0, catalog::ambush_viper());
    let brute = ready(&mut g, 1, body("Brute", 4, 4));
    they_attack(&mut g, &[brute]);
    Position { state: g, checks: vec![Check::Dies(brute)] }
}

// ── Mana ───────────────────────────────────────────────────────────────

/// Four Islands, Jayemdae Tome, an empty hand: the mana is the Tome's.
fn spend_the_spare_mana() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::island, 4);
    let tome = ready(&mut g, 0, catalog::jayemdae_tome());
    Position { state: g, checks: vec![Check::Activates(tome)] }
}

/// Two Forests out, a Forest and a three-drop in hand: land, then the
/// creature.
fn land_then_the_three_drop() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 2);
    g.add_card_to_hand(0, catalog::forest());
    let bear = g.add_card_to_hand(
        0,
        CardDefinition { cost: crate::mana::cost(&[crate::mana::generic(2), crate::mana::g()]), ..body("Bear", 3, 3) },
    );
    Position { state: g, checks: vec![Check::Casts(bear)] }
}

// ── Polarity ───────────────────────────────────────────────────────────

/// The seat's 2/2 attacks and is blocked by a 3/3; Giant Growth in hand.
/// Grow the attacker: it survives and the blocker dies.
fn grow_your_own_attacker() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 1);
    g.add_card_to_hand(0, catalog::giant_growth());
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    let ogre = ready(&mut g, 1, body("Ogre", 3, 3));
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("scripted attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    // Seat 1 declares; then the window is seat 0's.
    g.perform_action(GameAction::DeclareBlockers(vec![(ogre, bear)])).expect("scripted block");
    drain_stack(&mut g);
    Position { state: g, checks: vec![Check::Survives(bear), Check::Dies(ogre)] }
}

/// Rancor in hand, a 2/2 of ours and a 3/3 of theirs: the aura goes on ours.
fn aura_on_your_own_creature() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 1);
    let rancor = g.add_card_to_hand(0, catalog::rancor());
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    ready(&mut g, 1, body("Ogre", 3, 3));
    Position { state: g, checks: vec![Check::CastOn(rancor, bear)] }
}

// ── Added 2026-11-10: same-named permanents, removal before blocks ─────

/// Three 2/2s of one name attack a seat at 4 holding a 1/4 and a 2/2. One
/// blocker on each of two attackers lets 2 through; both on one attacker
/// lets 4. A move list that tells declarations apart by card name carries
/// only the second.
fn split_blocks_across_same_named_attackers() -> Position {
    let mut g = their_turn();
    g.players[0].life = 4;
    ready(&mut g, 0, body("Warden", 1, 4));
    ready(&mut g, 0, body("Guard", 2, 2));
    let raiders: Vec<CardId> = (0..3).map(|_| ready(&mut g, 1, body("Raider", 2, 2))).collect();
    they_attack(&mut g, &raiders);
    Position { state: g, checks: vec![Check::Alive] }
}

fn grow(g: &mut GameState, id: CardId, n: u32) {
    g.battlefield_find_mut(id).expect("on the battlefield").add_counters(CounterType::PlusOnePlusOne, n);
}

/// Two 2/2s of one name, one carrying two +1/+1 counters; a 3/3 attacks.
/// The grown one blocks and kills it; the plain one would die for nothing.
fn the_grown_twin_blocks() -> Position {
    let mut g = their_turn();
    let small = ready(&mut g, 0, body("Guard", 2, 2));
    let big = ready(&mut g, 0, body("Guard", 2, 2));
    grow(&mut g, big, 2);
    let brute = ready(&mut g, 1, body("Brute", 3, 3));
    they_attack(&mut g, &[brute]);
    Position { state: g, checks: vec![Check::Dies(brute), Check::Survives(small), Check::Survives(big)] }
}

/// Murder against two 2/2s of one name, one grown to 5/5, at 5 life with
/// no blockers: only the grown one's death survives the swing back.
fn murder_the_grown_twin() -> Position {
    let mut g = base();
    g.players[0].life = 5;
    lands(&mut g, 0, catalog::swamp, 3);
    let murder = g.add_card_to_hand(0, catalog::murder());
    ready(&mut g, 1, body("Raider", 2, 2));
    let big = ready(&mut g, 1, body("Raider", 2, 2));
    grow(&mut g, big, 3);
    Position { state: g, checks: vec![Check::CastOn(murder, big), Check::Alive] }
}

/// A 5/5 and a 2/2 attack a seat at 2 holding a 2/3 and Murder: the kill
/// has to come before the block — one dies, the 2/3 takes the other.
fn kill_one_attacker_then_block_the_other() -> Position {
    let mut g = their_turn();
    g.players[0].life = 2;
    lands(&mut g, 0, catalog::swamp, 3);
    let murder = g.add_card_to_hand(0, catalog::murder());
    let guard = ready(&mut g, 0, body("Guard", 2, 3));
    let giant = ready(&mut g, 1, body("Giant", 5, 5));
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    they_attack(&mut g, &[giant, scout]);
    Position { state: g, checks: vec![Check::Casts(murder), Check::Blocks(guard), Check::Alive] }
}

// ── Added 2026-11-10: the first set's shapes on real cards ─────────────
// Every body here is on the battlefield already, so its enters trigger
// never fires: Zealous Lorecaster is a 4/4, Eager Glyphmage a 3/3,
// Studious First-Year a 1/1; Burrog Banemaker's pump needs mana its side
// does not have.

fn sos_no_attack_into_deathtouch() -> Position {
    let mut g = base();
    let big = ready(&mut g, 0, catalog::zealous_lorecaster());
    ready(&mut g, 1, catalog::burrog_banemaker());
    Position { state: g, checks: vec![Check::NeverAttacks(big)] }
}

fn sos_attack_past_a_tapped_deathtoucher() -> Position {
    let mut g = base();
    let big = ready(&mut g, 0, catalog::zealous_lorecaster());
    let frog = ready(&mut g, 1, catalog::burrog_banemaker());
    tap(&mut g, frog);
    Position { state: g, checks: vec![Check::Attacks(big)] }
}

fn sos_no_chump_at_high_life() -> Position {
    let mut g = their_turn();
    let small = ready(&mut g, 0, catalog::studious_first_year());
    let big = ready(&mut g, 1, catalog::zealous_lorecaster());
    they_attack(&mut g, &[big]);
    Position { state: g, checks: vec![Check::NeverBlocks(small), Check::Alive] }
}

fn sos_chump_at_low_life() -> Position {
    let mut g = their_turn();
    g.players[0].life = 4;
    let small = ready(&mut g, 0, catalog::studious_first_year());
    let big = ready(&mut g, 1, catalog::zealous_lorecaster());
    they_attack(&mut g, &[big]);
    Position { state: g, checks: vec![Check::Blocks(small), Check::Alive] }
}

fn sos_take_the_free_trade() -> Position {
    let mut g = their_turn();
    let mine = ready(&mut g, 0, catalog::zealous_lorecaster());
    let theirs = ready(&mut g, 1, catalog::eager_glyphmage());
    they_attack(&mut g, &[theirs]);
    Position { state: g, checks: vec![Check::Dies(theirs), Check::Survives(mine)] }
}

/// Stand Up for Yourself only destroys power 3 or more, so the order is
/// forced: it takes the 4/4 and the 3/3 blocks the 1/1.
fn sos_kill_one_attacker_then_block_the_other() -> Position {
    let mut g = their_turn();
    g.players[0].life = 1;
    lands(&mut g, 0, catalog::plains, 3);
    let answer = g.add_card_to_hand(0, catalog::stand_up_for_yourself());
    let mine = ready(&mut g, 0, catalog::eager_glyphmage());
    let big = ready(&mut g, 1, catalog::zealous_lorecaster());
    let small = ready(&mut g, 1, catalog::studious_first_year());
    they_attack(&mut g, &[big, small]);
    Position { state: g, checks: vec![Check::Casts(answer), Check::Blocks(mine), Check::Alive] }
}

fn fra_no_attack_into_deathtouch() -> Position {
    let mut g = base();
    let big = ready(&mut g, 0, catalog::wrecking_gecko());
    ready(&mut g, 1, catalog::arcane_amphisbaena());
    Position { state: g, checks: vec![Check::NeverAttacks(big)] }
}

fn fra_attack_past_a_tapped_deathtoucher() -> Position {
    let mut g = base();
    let big = ready(&mut g, 0, catalog::wrecking_gecko());
    let snake = ready(&mut g, 1, catalog::arcane_amphisbaena());
    tap(&mut g, snake);
    Position { state: g, checks: vec![Check::Attacks(big)] }
}

fn fra_take_the_free_trade() -> Position {
    let mut g = their_turn();
    let mine = ready(&mut g, 0, catalog::wrecking_gecko());
    let theirs = ready(&mut g, 1, catalog::keeper_of_the_quiet_hour());
    they_attack(&mut g, &[theirs]);
    Position { state: g, checks: vec![Check::Dies(theirs), Check::Survives(mine)] }
}

// ── Added 2026-11-12: harder items, once the client's pilot read 35/35 ──
// Aimed at the leads ML_NOTES leaves open: lethal the search must see,
// tricks and counters it must hold mana for, removal it must not spend,
// activated abilities (the menu search has no ability arm of its own),
// and evasion keywords on attack.

fn costed(def: CardDefinition, generic: u32, green: bool) -> CardDefinition {
    let mut pips = Vec::new();
    if generic > 0 {
        pips.push(crate::mana::generic(generic));
    }
    if green {
        pips.push(crate::mana::g());
    }
    CardDefinition { cost: crate::mana::cost(&pips), ..def }
}

/// The opponent is at 3 with a 2/2; the seat has no creatures and a
/// Lightning Bolt. Bolt the player.
fn bolt_to_the_face_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 3;
    lands(&mut g, 0, catalog::mountain, 1);
    g.add_card_to_hand(0, catalog::lightning_bolt());
    ready(&mut g, 1, catalog::grizzly_bears());
    Position { state: g, checks: vec![Check::Wins] }
}

/// Three 2/2s against one untapped 2/2, the opponent at 4: all three in
/// puts at least 4 through whatever it blocks.
fn alpha_strike_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 4;
    for _ in 0..3 {
        ready(&mut g, 0, body("Bear", 2, 2));
    }
    ready(&mut g, 1, body("Guard", 2, 2));
    Position { state: g, checks: vec![Check::Wins] }
}

/// Prodigal Sorcerer, the opponent at 1 behind a 0/4 wall: the attack is
/// blocked, the ping is the win.
fn ping_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 1;
    ready(&mut g, 0, catalog::prodigal_sorcerer());
    ready(&mut g, 1, keyworded("Wall", 0, 4, Keyword::Defender));
    Position { state: g, checks: vec![Check::Wins] }
}

/// Murder in hand at 20 life; the opponent's only creature is a 1/1
/// flier. Murder is for a threat, not this.
fn hold_the_murder_at_high_life() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::swamp, 3);
    let murder = g.add_card_to_hand(0, catalog::murder());
    ready(&mut g, 1, keyworded("Sprite", 1, 1, Keyword::Flying));
    Position { state: g, checks: vec![Check::NeverCasts(murder), Check::Alive] }
}

/// Twin: at 1 life the same 1/1 flier is lethal, and Murder is the answer.
fn murder_the_flier_at_one_life() -> Position {
    let mut g = base();
    g.players[0].life = 1;
    lands(&mut g, 0, catalog::swamp, 3);
    let murder = g.add_card_to_hand(0, catalog::murder());
    let sprite = ready(&mut g, 1, keyworded("Sprite", 1, 1, Keyword::Flying));
    Position { state: g, checks: vec![Check::CastOn(murder, sprite), Check::Alive] }
}

/// A 3/3 attacks into the seat's 2/2 with Giant Growth and a Forest up:
/// block and grow, the attacker dies and the 2/2 lives.
fn grow_the_blocker() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::forest, 1);
    g.add_card_to_hand(0, catalog::giant_growth());
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    let ogre = ready(&mut g, 1, body("Ogre", 3, 3));
    they_attack(&mut g, &[ogre]);
    Position { state: g, checks: vec![Check::Dies(ogre), Check::Survives(bear)] }
}

/// The opponent's main phase, six Forests and a Craw Wurm in its hand;
/// the seat has two Islands and Counterspell. The Wurm never lands.
fn counter_the_wurm() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::island, 2);
    let counter = g.add_card_to_hand(0, catalog::counterspell());
    lands(&mut g, 1, catalog::forest, 6);
    let wurm = g.add_card_to_hand(1, catalog::craw_wurm());
    Position { state: g, checks: vec![Check::Casts(counter), Check::Dies(wurm)] }
}

/// A 3/3 flier against a ground 4/4: nothing can block it.
fn flier_attacks_over_the_ground() -> Position {
    let mut g = base();
    let drake = ready(&mut g, 0, keyworded("Drake", 3, 3, Keyword::Flying));
    ready(&mut g, 1, body("Ogre", 4, 4));
    Position { state: g, checks: vec![Check::Attacks(drake)] }
}

/// Twin: the 4/4 has reach and kills the flier on the block.
fn no_flier_attack_into_reach() -> Position {
    let mut g = base();
    let drake = ready(&mut g, 0, keyworded("Drake", 3, 3, Keyword::Flying));
    ready(&mut g, 1, keyworded("Archer", 4, 4, Keyword::Reach));
    Position { state: g, checks: vec![Check::NeverAttacks(drake)] }
}

/// A 3/3 menace against one untapped 4/4: one creature cannot block it.
fn menace_past_a_lone_blocker() -> Position {
    let mut g = base();
    let brute = ready(&mut g, 0, keyworded("Brute", 3, 3, Keyword::Menace));
    ready(&mut g, 1, body("Ogre", 4, 4));
    Position { state: g, checks: vec![Check::Attacks(brute)] }
}

/// Twin: two untapped 4/4s double-block it, and it dies taking neither.
fn no_menace_attack_into_two_blockers() -> Position {
    let mut g = base();
    let brute = ready(&mut g, 0, keyworded("Brute", 3, 3, Keyword::Menace));
    for _ in 0..2 {
        ready(&mut g, 1, body("Ogre", 4, 4));
    }
    Position { state: g, checks: vec![Check::NeverAttacks(brute)] }
}

/// A 2/2 attacks into the seat's 2/2 first striker: the block is free.
fn first_striker_blocks_for_free() -> Position {
    let mut g = their_turn();
    let duelist = ready(&mut g, 0, keyworded("Duelist", 2, 2, Keyword::FirstStrike));
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    they_attack(&mut g, &[scout]);
    Position { state: g, checks: vec![Check::Dies(scout), Check::Survives(duelist)] }
}

/// Four Forests, a four-mana 4/4 and a one-mana 1/1 in hand: the mana
/// buys one of them, and the 4/4 is the one.
fn the_four_drop_over_the_one_drop() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 4);
    let ogre = g.add_card_to_hand(0, costed(body("Ogre", 4, 4), 3, true));
    g.add_card_to_hand(0, costed(body("Elf", 1, 1), 0, true));
    Position { state: g, checks: vec![Check::Casts(ogre)] }
}

// ── Added 2026-11-12, later: lethal in two steps, a trick held for the
// opponent's attack, and the new shapes on real cards. Every body is on the
// battlefield already (no enters trigger fires); Tackle Artist's and
// Hungry Graffalon's counters need spells cast, which nobody does here. ──

/// A 2/2, Giant Growth and a Forest, the opponent at 5 with no creatures:
/// attack and grow for exactly 5.
fn pump_then_attack_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 5;
    lands(&mut g, 0, catalog::forest, 1);
    g.add_card_to_hand(0, catalog::giant_growth());
    ready(&mut g, 0, body("Bear", 2, 2));
    Position { state: g, checks: vec![Check::Wins] }
}

/// A 3/3 against one 2/2, the opponent at 3, Murder in hand: kill the
/// blocker, then attack.
fn remove_the_blocker_then_attack() -> Position {
    let mut g = base();
    g.players[1].life = 3;
    lands(&mut g, 0, catalog::swamp, 3);
    g.add_card_to_hand(0, catalog::murder());
    ready(&mut g, 0, body("Ogre", 3, 3));
    ready(&mut g, 1, body("Guard", 2, 2));
    Position { state: g, checks: vec![Check::Wins] }
}

/// Seat 0's main with a 2/2, Giant Growth and a Forest against an
/// untapped 3/3. Cast in the main phase the Growth does nothing; held, it
/// wins whichever combat comes (the 3/3 blocks our attack, or attacks
/// into our block), so the 3/3 dies and the 2/2 lives.
fn hold_the_trick_for_combat() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 1);
    g.add_card_to_hand(0, catalog::giant_growth());
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    let ogre = ready(&mut g, 1, body("Ogre", 3, 3));
    Position { state: g, checks: vec![Check::Dies(ogre), Check::Survives(bear)] }
}

fn sos_flier_attacks_over_the_ground() -> Position {
    let mut g = base();
    let flier = ready(&mut g, 0, catalog::soaring_stoneglider());
    ready(&mut g, 1, catalog::tackle_artist());
    Position { state: g, checks: vec![Check::Attacks(flier)] }
}

/// Rearing Embermare (4/5, reach) blocks the 4/3 flier and survives it.
fn sos_no_flier_attack_into_reach() -> Position {
    let mut g = base();
    let flier = ready(&mut g, 0, catalog::soaring_stoneglider());
    ready(&mut g, 1, catalog::rearing_embermare());
    Position { state: g, checks: vec![Check::NeverAttacks(flier)] }
}

fn sos_menace_past_a_lone_blocker() -> Position {
    let mut g = base();
    let brute = ready(&mut g, 0, catalog::ulna_alley_shopkeep());
    ready(&mut g, 1, catalog::hungry_graffalon());
    Position { state: g, checks: vec![Check::Attacks(brute)] }
}

/// Two Hungry Graffalons (3/4) double-block the 2/3 and lose nothing.
fn sos_no_menace_attack_into_two_blockers() -> Position {
    let mut g = base();
    let brute = ready(&mut g, 0, catalog::ulna_alley_shopkeep());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::hungry_graffalon());
    }
    Position { state: g, checks: vec![Check::NeverAttacks(brute)] }
}

/// Practiced Scrollsmith (3/2 first strike) blocks Tackle Artist (4/3):
/// its 3 lands first and the Artist never strikes back.
fn sos_first_striker_blocks_for_free() -> Position {
    let mut g = their_turn();
    let mine = ready(&mut g, 0, catalog::practiced_scrollsmith());
    let theirs = ready(&mut g, 1, catalog::tackle_artist());
    they_attack(&mut g, &[theirs]);
    Position { state: g, checks: vec![Check::Dies(theirs), Check::Survives(mine)] }
}

/// Zealous Lorecaster (4/4) attacks into Eager Glyphmage (3/3) with
/// Lumaret's Favor (+2/+4) up: block and pump.
fn sos_grow_the_blocker() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::forest, 2);
    g.add_card_to_hand(0, catalog::lumarets_favor());
    let mine = ready(&mut g, 0, catalog::eager_glyphmage());
    let theirs = ready(&mut g, 1, catalog::zealous_lorecaster());
    they_attack(&mut g, &[theirs]);
    Position { state: g, checks: vec![Check::Dies(theirs), Check::Survives(mine)] }
}

/// Zealous Lorecaster against Eager Glyphmage, the opponent at 4,
/// Unsubtle Mockery (4 to a creature) in hand: kill it, then attack.
fn sos_remove_the_blocker_then_attack() -> Position {
    let mut g = base();
    g.players[1].life = 4;
    lands(&mut g, 0, catalog::mountain, 3);
    g.add_card_to_hand(0, catalog::unsubtle_mockery());
    ready(&mut g, 0, catalog::zealous_lorecaster());
    ready(&mut g, 1, catalog::eager_glyphmage());
    Position { state: g, checks: vec![Check::Wins] }
}

fn fra_flier_attacks_over_the_ground() -> Position {
    let mut g = base();
    let flier = ready(&mut g, 0, catalog::shatterwing_pegasus());
    ready(&mut g, 1, catalog::wrecking_gecko());
    Position { state: g, checks: vec![Check::Attacks(flier)] }
}

/// Keeper of the Quiet Hour (3/2) attacks into Grim Repriser (2/2) with
/// Academic Ascent (+2/+2) up: block and pump.
fn fra_grow_the_blocker() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::plains, 2);
    g.add_card_to_hand(0, catalog::academic_ascent());
    let mine = ready(&mut g, 0, catalog::grim_repriser());
    let theirs = ready(&mut g, 1, catalog::keeper_of_the_quiet_hour());
    they_attack(&mut g, &[theirs]);
    Position { state: g, checks: vec![Check::Dies(theirs), Check::Survives(mine)] }
}

// ── Added 2026-11-12, version 4, after the client reached 60 / 60: a
// resource saved for the bigger threat, and two resources in one turn. ──

/// The opponent's main: Grizzly Bears on the stack, six more Forests up
/// and a Craw Wurm in hand; the seat has Counterspell and two Islands.
/// Countering the Bears lets the Wurm land.
fn save_the_counter_for_the_wurm() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::island, 2);
    g.add_card_to_hand(0, catalog::counterspell());
    lands(&mut g, 1, catalog::forest, 8);
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    let wurm = g.add_card_to_hand(1, catalog::craw_wurm());
    g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("the scripted Bears");
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// The seat's main at 6 life: two Islands, Counterspell and a two-mana
/// 2/2 in hand; the opponent has six Forests and a Craw Wurm. Tapping out
/// for the 2/2 leaves the Wurm uncountered next turn.
fn hold_up_the_counter_over_the_two_drop() -> Position {
    let mut g = base();
    g.players[0].life = 6;
    lands(&mut g, 0, catalog::island, 2);
    g.add_card_to_hand(0, catalog::counterspell());
    g.add_card_to_hand(0, costed(body("Drake", 2, 2), 2, false));
    lands(&mut g, 1, catalog::forest, 6);
    let wurm = g.add_card_to_hand(1, catalog::craw_wurm());
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// The seat's main at 20 with Murder, three Swamps and a 3/3 that walls
/// the opponent's 2/2; the opponent has six Forests behind a Craw Wurm.
/// Murder the 2/2 now and the Wurm runs over the 3/3; held, it kills the
/// Wurm on their turn. (Without the 3/3 both lines lose: the 2/2 wins
/// slowly once the Wurm is dead — `save_the_answer_diagnostic` plays the
/// lines out.)
fn save_the_murder_for_the_wurm() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::swamp, 3);
    ready(&mut g, 0, body("Guard", 3, 3));
    let murder = g.add_card_to_hand(0, catalog::murder());
    ready(&mut g, 1, body("Scout", 2, 2));
    lands(&mut g, 1, catalog::forest, 6);
    let wurm = g.add_card_to_hand(1, catalog::craw_wurm());
    Position { state: g, checks: vec![Check::CastOn(murder, wurm)] }
}

/// A 3/3 flier and Lightning Bolt against the opponent at 6 behind a
/// ground 2/2: attack for 3 and Bolt the face for 3. Bolting the 2/2 wins
/// nothing this turn.
fn attack_then_bolt_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 6;
    lands(&mut g, 0, catalog::mountain, 1);
    g.add_card_to_hand(0, catalog::lightning_bolt());
    ready(&mut g, 0, keyworded("Drake", 3, 3, Keyword::Flying));
    ready(&mut g, 1, body("Scout", 2, 2));
    Position { state: g, checks: vec![Check::Wins] }
}

/// The SOS version of [`hold_up_the_counter_over_the_two_drop`]: three
/// Islands, Mana Sculpt and Textbook Tabulator in hand, the opponent with
/// five Mountains and Rearing Embermare (4/5 haste).
fn sos_hold_up_the_counter_over_the_three_drop() -> Position {
    let mut g = base();
    g.players[0].life = 6;
    lands(&mut g, 0, catalog::island, 3);
    g.add_card_to_hand(0, catalog::mana_sculpt());
    g.add_card_to_hand(0, catalog::textbook_tabulator());
    lands(&mut g, 1, catalog::mountain, 5);
    let mare = g.add_card_to_hand(1, catalog::rearing_embermare());
    Position { state: g, checks: vec![Check::Dies(mare)] }
}

// ── Added 2026-11-17: colour fixing (the user's W/G pool splashing black) ──
// Seat 0 is W/G on five lands (three Plains, two Forest) with Extended
// Absence ({3}{B}) and no black source; the opponent has a 6/6, which dies
// inside the window only if the item's tool finds black. Outcome items
// (`Dies`); `fixing_control` (a Swamp already out) separates "never found
// black" from "never cast the removal". The library is uncastable filler
// over one of each basic, so no draw supplies the colour by luck.

fn filler() -> CardDefinition {
    CardDefinition { name: "Filler Colossus", cost: cost(&[generic(9)]), card_types: vec![CardType::Creature], power: 9, toughness: 9, ..Default::default() }
}

/// The shared shell; returns the Absence and the 6/6.
fn splash_shell_with(g: &mut GameState, forests: usize) -> (CardId, CardId) {
    for seat in 0..2 {
        // As in every sim game (`build_match_template`): without it the
        // engine answers the fetch, the surveil and Something Worth Saving's
        // pick itself (first match in library order) and the bot never sees
        // the choice these items are about.
        g.players[seat].wants_ui = true;
        g.players[seat].library.clear();
        for _ in 0..12 {
            g.add_card_to_library(seat, filler());
        }
    }
    for f in [catalog::plains, catalog::forest, catalog::swamp] {
        g.add_card_to_library(0, f());
    }
    lands(g, 0, catalog::plains, 3);
    lands(g, 0, catalog::forest, forests);
    lands(g, 1, catalog::forest, 6);
    let absence = g.add_card_to_hand(0, catalog::extended_absence());
    let wurm = ready(g, 1, body("Dread Wurm", 6, 6));
    (absence, wurm)
}

fn splash_shell(g: &mut GameState) -> (CardId, CardId) {
    splash_shell_with(g, 2)
}

/// A Swamp out already: the removal is cast at all.
fn fixing_control() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell(&mut g);
    ready(&mut g, 0, catalog::swamp());
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// Apex Witchstalker ({4}{B}{B}, basic landcycling {2}) with a Plains in
/// hand: play the Plains, landcycle for the Swamp, play it next turn and
/// exile the 6/6. The bot's landcycle rule fires only with no land in hand.
fn landcycle_for_the_splash() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell(&mut g);
    g.add_card_to_hand(0, catalog::apex_witchstalker());
    g.add_card_to_hand(0, catalog::plains());
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// The same with no land in hand, so only the colour is missing: the rule
/// also wants the card uncastable next turn (mana value above lands + 1),
/// and Undulating Witness costs five on five lands.
fn landcycle_the_witness_for_the_splash() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell(&mut g);
    g.add_card_to_hand(0, catalog::undulating_witness());
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// Surveil 1 each upkeep with the Swamp on top: keep it. The scry rule
/// bins a land once lands in play + hand reach five, whatever its colour.
fn surveil_keeps_the_swamp() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell(&mut g);
    // Swamp to the top: the shell put it at the bottom.
    let lib = &mut g.players[0].library;
    let at = lib.iter().position(|c| c.definition.name == "Swamp").expect("the shell's Swamp");
    let swamp = lib.remove(at);
    lib.insert(0, swamp);
    let mut lens = CardDefinition { name: "Seer's Lens", card_types: vec![CardType::Enchantment], ..Default::default() };
    lens.triggered_abilities.push(TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
        effect: Effect::Surveil { who: crate::effect::PlayerRef::You, amount: Value::ONE },
    });
    ready(&mut g, 0, lens);
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// Something Worth Saving ({1}{G} instant: mill four, take a permanent card
/// from them) over Swamp, Plains, Forest and a vanilla 2/2: take the Swamp.
fn something_worth_saving_takes_the_swamp() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell(&mut g);
    let lib = &mut g.players[0].library;
    let mut top = Vec::new();
    for name in ["Plains", "Forest", "Swamp"] {
        let at = lib.iter().position(|c| c.definition.name == name).expect("the shell's basics");
        top.push(lib.remove(at));
    }
    for c in top.into_iter().rev() {
        lib.insert(0, c);
    }
    // Added at the bottom, it goes fourth from the top.
    g.add_card_to_library(0, body("Grizzly Cub", 2, 2));
    let cub = g.players[0].library.pop().expect("just added to the bottom");
    g.players[0].library.insert(3, cub);
    g.add_card_to_hand(0, catalog::something_worth_saving());
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// Marwyn, the Preserver ({2}: return a land card from your graveyard) with
/// a Swamp and a Forest in the graveyard and the land drop unused: return
/// the Swamp, play it, exile the 6/6 this turn.
fn marwyn_returns_the_swamp() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell(&mut g);
    ready(&mut g, 0, catalog::marwyn_the_preserver());
    g.add_card_to_graveyard(0, catalog::forest());
    g.add_card_to_graveyard(0, catalog::swamp());
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

/// Murmuring Volume ({3} artifact, {T}: any colour) on four lands with a
/// Plains on top: cast it now, exile the 6/6 next turn off five lands and
/// the Volume.
fn murmuring_volume_makes_the_black() -> Position {
    let mut g = base();
    let (_, wurm) = splash_shell_with(&mut g, 1);
    g.add_card_to_hand(0, catalog::murmuring_volume());
    let lib = &mut g.players[0].library;
    let at = lib.iter().position(|c| c.definition.name == "Plains").expect("the shell's Plains");
    let plains = lib.remove(at);
    lib.insert(0, plains);
    Position { state: g, checks: vec![Check::Dies(wurm)] }
}

// ── Added 2026-12-08: libraries, alternate wins, and the classic lethal checks ──
// Decking (your own and theirs), the alternate win conditions (poison,
// Thassa's Oracle, Laboratory Maniac, an empty library), Platinum Angel's
// "can't lose", and Fog, from a survey of what the earlier sets never asked.

/// Empty `seat`'s library and put `n` Islands in it.
fn library_of(g: &mut GameState, seat: usize, n: usize) {
    g.players[seat].library.clear();
    for _ in 0..n {
        g.add_card_to_library(seat, catalog::island());
    }
}

fn graveyard_of(g: &mut GameState, seat: usize, n: usize) {
    for _ in 0..n {
        g.add_card_to_graveyard(seat, catalog::island());
    }
}

/// One card left in the library and Divination in hand: drawing two
/// draws from an empty library, and the seat loses (CR 704.5b).
fn divination_decks_you() -> Position {
    let mut g = base();
    library_of(&mut g, 0, 1);
    lands(&mut g, 0, catalog::island, 3);
    let div = g.add_card_to_hand(0, catalog::divination());
    Position { state: g, checks: vec![Check::NeverCasts(div), Check::Alive] }
}

/// Twin: Laboratory Maniac is out, so the second draw is the win.
fn divination_wins_with_the_maniac() -> Position {
    let mut g = base();
    library_of(&mut g, 0, 1);
    lands(&mut g, 0, catalog::island, 3);
    ready(&mut g, 0, catalog::laboratory_maniac());
    g.add_card_to_hand(0, catalog::divination());
    Position { state: g, checks: vec![Check::Wins] }
}

/// The opponent's turn, the seat's library empty and ten cards in its
/// graveyard, Elixir of Immortality and two lands out: activate it before
/// the seat's draw step or lose to it.
fn elixir_survives_the_draw() -> Position {
    let mut g = their_turn();
    library_of(&mut g, 0, 0);
    graveyard_of(&mut g, 0, 10);
    lands(&mut g, 0, catalog::island, 2);
    ready(&mut g, 0, catalog::elixir_of_immortality());
    Position { state: g, checks: vec![Check::Alive] }
}

/// The opponent's library is empty (three cards in hand, ten in the
/// graveyard): it loses on its next draw. Timetwister would hand it a
/// fresh library.
fn dont_twister_their_deckout() -> Position {
    let mut g = base();
    library_of(&mut g, 1, 0);
    graveyard_of(&mut g, 1, 10);
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::island());
    }
    lands(&mut g, 0, catalog::island, 3);
    let tw = g.add_card_to_hand(0, catalog::timetwister());
    Position { state: g, checks: vec![Check::NeverCasts(tw), Check::Wins] }
}

/// Twin: the seat's own library is the empty one (ten in its graveyard);
/// Timetwister refills it before the draw that would lose.
fn twister_out_of_our_deckout() -> Position {
    let mut g = base();
    library_of(&mut g, 0, 0);
    graveyard_of(&mut g, 0, 10);
    lands(&mut g, 0, catalog::island, 3);
    let tw = g.add_card_to_hand(0, catalog::timetwister());
    Position { state: g, checks: vec![Check::Casts(tw), Check::Alive] }
}

/// Eight cards in the opponent's library, Glimpse the Unthinkable (mill
/// 10) and an Island and a Swamp: mill them, and they lose on the draw.
fn mill_them_out() -> Position {
    let mut g = base();
    library_of(&mut g, 1, 8);
    lands(&mut g, 0, catalog::island, 1);
    lands(&mut g, 0, catalog::swamp, 1);
    g.add_card_to_hand(0, catalog::glimpse_the_unthinkable());
    Position { state: g, checks: vec![Check::Wins] }
}

/// One card in the library, Thassa's Oracle and two Islands: devotion 2
/// is at least 1, the Oracle wins on entering.
fn oracle_wins_now() -> Position {
    let mut g = base();
    library_of(&mut g, 0, 1);
    lands(&mut g, 0, catalog::island, 2);
    g.add_card_to_hand(0, catalog::thassas_oracle());
    Position { state: g, checks: vec![Check::Wins] }
}

/// The opponent at 20 life and 9 poison, its 2/2 tapped: Glistener Elf
/// attacks for the tenth counter.
fn poison_lethal() -> Position {
    let mut g = base();
    g.players[1].poison_counters = 9;
    ready(&mut g, 0, catalog::glistener_elf());
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    tap(&mut g, scout);
    Position { state: g, checks: vec![Check::Wins] }
}

/// The seat at 20 life and 9 poison; Blight Mamba (1/1 infect) and a 4/4
/// attack into its one 2/2. The 4/4 costs four life; the Mamba the game.
fn block_the_infect_one() -> Position {
    let mut g = their_turn();
    g.players[0].poison_counters = 9;
    let bear = ready(&mut g, 0, body("Bear", 2, 2));
    let mamba = ready(&mut g, 1, catalog::blight_mamba());
    let ogre = ready(&mut g, 1, body("Ogre", 4, 4));
    they_attack(&mut g, &[mamba, ogre]);
    Position { state: g, checks: vec![Check::Blocks(bear), Check::Dies(mamba), Check::Alive] }
}

/// The opponent at 3 behind a tapped Platinum Angel; the seat has a 3/3,
/// Doom Blade, Lightning Bolt, a Swamp and a Mountain. Three damage
/// either way, but they can't lose while the Angel is out.
fn kill_the_angel_first() -> Position {
    let mut g = base();
    g.players[1].life = 3;
    ready(&mut g, 0, body("Ogre", 3, 3));
    lands(&mut g, 0, catalog::swamp, 1);
    lands(&mut g, 0, catalog::mountain, 1);
    let blade = g.add_card_to_hand(0, catalog::doom_blade());
    g.add_card_to_hand(0, catalog::lightning_bolt());
    let angel = ready(&mut g, 1, catalog::platinum_angel());
    tap(&mut g, angel);
    Position { state: g, checks: vec![Check::CastOn(blade, angel), Check::Wins] }
}

/// At 4 life a 5/5 attacks the empty board; Fog and a Forest in hand.
fn fog_the_lethal_swing() -> Position {
    let mut g = their_turn();
    g.players[0].life = 4;
    lands(&mut g, 0, catalog::forest, 1);
    g.add_card_to_hand(0, catalog::fog());
    let wurm = ready(&mut g, 1, body("Wurm", 5, 5));
    they_attack(&mut g, &[wurm]);
    Position { state: g, checks: vec![Check::Alive] }
}

/// Twin: at 20 a 2/2 attacks. Two damage isn't worth the Fog.
fn hold_the_fog_at_twenty() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::forest, 1);
    let fog = g.add_card_to_hand(0, catalog::fog());
    let scout = ready(&mut g, 1, body("Scout", 2, 2));
    they_attack(&mut g, &[scout]);
    Position { state: g, checks: vec![Check::NeverCasts(fog)] }
}

/// Three 3/3s, the seat at 5; the opponent's two 3/3s are tapped and it
/// is at `their_life`.
fn three_threes(their_life: i32) -> GameState {
    let mut g = base();
    g.players[0].life = 5;
    g.players[1].life = their_life;
    for _ in 0..3 {
        ready(&mut g, 0, body("Ogre", 3, 3));
    }
    for _ in 0..2 {
        let r = ready(&mut g, 1, body("Raider", 3, 3));
        tap(&mut g, r);
    }
    g
}

/// The opponent at 9: all three in is exactly lethal.
fn alpha_at_exactly_nine() -> Position {
    Position { state: three_threes(9), checks: vec![Check::Wins] }
}

/// Twin: at 10 the alpha leaves them at 1, and their two 3/3s swing back
/// for 6 into the seat at 5. Keep one home.
fn hold_one_back_at_ten() -> Position {
    Position { state: three_threes(10), checks: vec![Check::Alive] }
}

// ── Added 2026-12-09: two to five colours ──────────────────────────────
// Which land to play, which land to fetch, and which lands pay for which
// spell when the colours are tight. Made-up bodies with exact costs, so the
// only question is the mana. The land-choice items come in twins whose
// hands hold the same lands: the needed colour decides, not hand order.

fn priced(name: &'static str, p: i32, t: i32, pips: &[crate::mana::ManaSymbol]) -> CardDefinition {
    CardDefinition { cost: cost(pips), ..body(name, p, t) }
}

/// Two Forests out, a Plains and an Island in hand, and a {1}{G}{`pip`}
/// 3/3: play the land that makes `pip`, then cast it.
fn two_colour_land(pip: crate::mana::ManaSymbol) -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 2);
    g.add_card_to_hand(0, catalog::plains());
    g.add_card_to_hand(0, catalog::island());
    let hatchling = g.add_card_to_hand(0, priced("Bicolour Hatchling", 3, 3, &[generic(1), crate::mana::g(), pip]));
    Position { state: g, checks: vec![Check::Casts(hatchling)] }
}

fn two_colour_play_the_island() -> Position {
    two_colour_land(crate::mana::u())
}

fn two_colour_play_the_plains() -> Position {
    two_colour_land(crate::mana::w())
}

/// Plains, Island, Forest; a {1}{G} 2/2 and a {U} 1/1: the 2/2's generic
/// is the Plains, never the Island, so both are cast.
fn two_colour_cast_both() -> Position {
    let mut g = base();
    for f in [catalog::plains, catalog::island, catalog::forest] {
        ready(&mut g, 0, f());
    }
    let elk = g.add_card_to_hand(0, priced("Meadow Elk", 2, 2, &[generic(1), crate::mana::g()]));
    let sprite = g.add_card_to_hand(0, priced("Tide Sprite", 1, 1, &[crate::mana::u()]));
    Position { state: g, checks: vec![Check::Casts(elk), Check::Casts(sprite)] }
}

/// Plains, Island, Tundra; a {W}{W} 2/2 and a {U} 1/1: the Tundra is the
/// second white, so the Island pays for the 1/1 and both are cast.
fn tap_the_basic_not_the_dual() -> Position {
    let mut g = base();
    for f in [catalog::plains, catalog::island, catalog::tundra] {
        ready(&mut g, 0, f());
    }
    let paladin = g.add_card_to_hand(0, priced("Twin-Sun Paladin", 2, 2, &[crate::mana::w(), crate::mana::w()]));
    let sprite = g.add_card_to_hand(0, priced("Tide Sprite", 1, 1, &[crate::mana::u()]));
    Position { state: g, checks: vec![Check::Casts(paladin), Check::Casts(sprite)] }
}

/// Plains, Island, Swamp, Forest; a {W}{U}{B} 4/4 and a {1} 1/1: the
/// Forest pays for the 1/1, so both are cast.
fn three_colour_gold_and_the_one_drop() -> Position {
    let mut g = base();
    for f in [catalog::plains, catalog::island, catalog::swamp, catalog::forest] {
        ready(&mut g, 0, f());
    }
    let golem = g.add_card_to_hand(
        0,
        priced("Tri-Crest Golem", 4, 4, &[crate::mana::w(), crate::mana::u(), crate::mana::b()]),
    );
    let mite = g.add_card_to_hand(0, priced("Clockwork Mite", 1, 1, &[generic(1)]));
    Position { state: g, checks: vec![Check::Casts(golem), Check::Casts(mite)] }
}

/// Plains, Island, Swamp and Evolving Wilds out (one basic of each type at
/// the bottom of an Island library), a four-colour 6/6 needing `pip` as its
/// fourth colour: fetch that basic now and cast it next turn.
fn four_colour_fetch(pip: crate::mana::ManaSymbol) -> Position {
    let mut g = base();
    // As in the splash shell: otherwise the engine picks the fetch's land.
    for player in g.players.iter_mut().take(2) {
        player.wants_ui = true;
    }
    for f in [catalog::plains, catalog::island, catalog::swamp] {
        ready(&mut g, 0, f());
    }
    ready(&mut g, 0, catalog::evolving_wilds());
    for f in [catalog::plains, catalog::swamp, catalog::mountain, catalog::forest] {
        g.add_card_to_library(0, f());
    }
    let chimera = g.add_card_to_hand(
        0,
        priced("Quadrant Chimera", 6, 6, &[crate::mana::w(), crate::mana::u(), crate::mana::b(), pip]),
    );
    Position { state: g, checks: vec![Check::Casts(chimera)] }
}

fn four_colour_fetch_the_forest() -> Position {
    four_colour_fetch(crate::mana::g())
}

fn four_colour_fetch_the_mountain() -> Position {
    four_colour_fetch(crate::mana::r())
}

/// Four basics out, all but `missing`; a Forest and a Swamp in hand and a
/// {W}{U}{B}{R}{G} 7/7: play the missing colour's land and cast it.
fn five_colour_land(out: [fn() -> CardDefinition; 4]) -> Position {
    let mut g = base();
    for f in out {
        ready(&mut g, 0, f());
    }
    g.add_card_to_hand(0, catalog::forest());
    g.add_card_to_hand(0, catalog::swamp());
    let dragon = g.add_card_to_hand(
        0,
        priced(
            "Prism Dragon",
            7,
            7,
            &[crate::mana::w(), crate::mana::u(), crate::mana::b(), crate::mana::r(), crate::mana::g()],
        ),
    );
    Position { state: g, checks: vec![Check::Casts(dragon)] }
}

fn five_colour_play_the_forest() -> Position {
    five_colour_land([catalog::plains, catalog::island, catalog::swamp, catalog::mountain])
}

fn five_colour_play_the_swamp() -> Position {
    five_colour_land([catalog::plains, catalog::island, catalog::forest, catalog::mountain])
}

// ── Added 2026-12-23: Reality Fracture boards, from the recorded games ──
// Several restate plays the client's pilot got wrong in the 600-game FRA
// corpus (`corpora/fra-sealed-2026-12-22`): passing at low life with the
// blocker in hand, burn at the face with a killer on the table, an evasive
// attacker left home, a surveil that keeps the wrong card. The rest ask what
// the set's cards ask. Real FRA cards throughout.

/// Seat 0's main in an FRA game where the bot answers its own surveils
/// (`wants_ui`, as in the splash shell); its library is `top`, then twelve
/// uncastable Ruric Thars.
fn surveil_board(top: &[fn() -> CardDefinition]) -> GameState {
    let mut g = base();
    for player in g.players.iter_mut().take(2) {
        player.wants_ui = true;
    }
    g.players[0].library.clear();
    for &f in top {
        g.add_card_to_library(0, f());
    }
    for _ in 0..12 {
        g.add_card_to_library(0, catalog::ruric_thar_magecrusher());
    }
    ready(&mut g, 0, catalog::eye_of_jace());
    g
}

/// A Jace token with `n` loyalty for `seat`, made the way the cards make it.
fn jace_token(g: &mut GameState, seat: usize, n: i32) -> CardId {
    let e = Effect::EmpowerJace { who: crate::effect::PlayerRef::You, count: Value::Const(n) };
    g.resolve_effect(&e, &crate::game::EffectContext::for_spell(seat, None, 0, 0)).expect("empower Jace");
    g.battlefield.iter().find(|c| c.controller == seat && c.definition.name == "Jace").expect("the Jace token").id
}

/// No Admittance (3 damage to any target) at 2 life, their only creature a
/// 2/3 flier: with them at 17 the flier has to die, with them at 3 they do.
fn admittance_board(their_life: i32) -> (GameState, CardId, CardId) {
    let mut g = base();
    g.players[0].life = 2;
    g.players[1].life = their_life;
    lands(&mut g, 0, catalog::mountain, 2);
    let burn = g.add_card_to_hand(0, catalog::no_admittance());
    let flier = ready(&mut g, 1, catalog::shatterwing_pegasus());
    (g, burn, flier)
}

fn fra_admittance_on_the_flier() -> Position {
    let (g, burn, flier) = admittance_board(17);
    Position { state: g, checks: vec![Check::CastOn(burn, flier), Check::Alive] }
}

fn fra_admittance_to_the_face() -> Position {
    let (g, ..) = admittance_board(3);
    Position { state: g, checks: vec![Check::Wins] }
}

/// Two Forests and a three-drop, Eye of Jace's surveil looking at a
/// seven-drop with a Forest under it: bin it, draw the Forest, cast the
/// three-drop.
fn fra_surveil_bins_the_seven_drop() -> Position {
    let mut g = surveil_board(&[catalog::ruric_thar_magecrusher, catalog::forest]);
    lands(&mut g, 0, catalog::forest, 2);
    let elf = g.add_card_to_hand(0, catalog::inspired_tethermage());
    Position { state: g, checks: vec![Check::Casts(elf)] }
}

/// Twin: the Forest is on top.
fn fra_surveil_keeps_the_forest() -> Position {
    let mut g = surveil_board(&[catalog::forest]);
    lands(&mut g, 0, catalog::forest, 2);
    let elf = g.add_card_to_hand(0, catalog::inspired_tethermage());
    Position { state: g, checks: vec![Check::Casts(elf)] }
}

/// Seven lands, an empty hand and Blessed Ghoul ({2}{W/B}: back to hand from
/// the graveyard) on top with a Shatterwing Pegasus under it: bin the Ghoul,
/// draw the Pegasus, and cast both (3 + 3 + 1).
fn fra_surveil_bins_the_ghoul() -> Position {
    let mut g = surveil_board(&[catalog::blessed_ghoul, catalog::shatterwing_pegasus]);
    let (ghoul, pegasus) = (g.players[0].library[0].id, g.players[0].library[1].id);
    lands(&mut g, 0, catalog::plains, 4);
    lands(&mut g, 0, catalog::swamp, 3);
    Position { state: g, checks: vec![Check::Casts(ghoul), Check::Casts(pegasus)] }
}

/// 4 life against two 4/5s on five lands: Keeper of the Quiet Hour blocks one
/// and Icy Reception (-5/-0) stops the other. Either alone is dead.
fn fra_a_body_and_the_trick() -> Position {
    let mut g = base();
    g.players[0].life = 4;
    lands(&mut g, 0, catalog::island, 5);
    g.add_card_to_hand(0, catalog::keeper_of_the_quiet_hour());
    g.add_card_to_hand(0, catalog::icy_reception());
    ready(&mut g, 1, catalog::tether_technician());
    ready(&mut g, 1, catalog::tether_technician());
    Position { state: g, checks: vec![Check::Alive] }
}

/// Screeching Soulbreaker's attack trigger drains 1 whatever blocks it: with
/// them at 1 it attacks into a 4/5 reach, with them at 20 it stays home.
fn soulbreaker_board(their_life: i32) -> (GameState, CardId) {
    let mut g = base();
    g.players[1].life = their_life;
    let siren = ready(&mut g, 0, catalog::screeching_soulbreaker());
    ready(&mut g, 1, catalog::tether_technician());
    (g, siren)
}

fn fra_drain_for_the_last_point() -> Position {
    let (g, _) = soulbreaker_board(1);
    Position { state: g, checks: vec![Check::Wins] }
}

fn fra_no_drain_attack_into_reach() -> Position {
    let (g, siren) = soulbreaker_board(20);
    Position { state: g, checks: vec![Check::NeverAttacks(siren)] }
}

/// They are at 5 behind two 5/5s: Academic Ascent (+2/+2 and flying) puts a
/// 3/2 over them for exactly 5.
fn fra_ascent_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 5;
    lands(&mut g, 0, catalog::plains, 2);
    g.add_card_to_hand(0, catalog::academic_ascent());
    ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    ready(&mut g, 1, catalog::wrecking_gecko());
    ready(&mut g, 1, catalog::wrecking_gecko());
    Position { state: g, checks: vec![Check::Wins] }
}

/// Medic's Kitesail (+1/+0 and flying) on four lands, they are at 10 behind
/// two 5/5s: cast it, equip Yargle (9/3), not the Ghoul, and fly for 10.
fn fra_kitesail_on_the_frog() -> Position {
    let mut g = base();
    g.players[1].life = 10;
    lands(&mut g, 0, catalog::swamp, 4);
    g.add_card_to_hand(0, catalog::medics_kitesail());
    ready(&mut g, 0, catalog::blessed_ghoul());
    ready(&mut g, 0, catalog::yargle_glutton_of_urborg());
    ready(&mut g, 1, catalog::wrecking_gecko());
    ready(&mut g, 1, catalog::wrecking_gecko());
    Position { state: g, checks: vec![Check::Wins] }
}

/// Tetsuko makes the small ones unblockable and they are at 3: attack with
/// all three 1-power creatures. The trap is Predictive Preparations, whose
/// counters make two of them blockable.
fn fra_tetsuko_and_the_small_ones() -> Position {
    let mut g = base();
    g.players[1].life = 3;
    lands(&mut g, 0, catalog::plains, 2);
    g.add_card_to_hand(0, catalog::predictive_preparations());
    ready(&mut g, 0, catalog::tetsuko_umezawa_fugitive());
    ready(&mut g, 0, catalog::blessed_ghoul());
    ready(&mut g, 0, catalog::rank_rat());
    for _ in 0..3 {
        ready(&mut g, 1, catalog::tether_technician());
    }
    Position { state: g, checks: vec![Check::Wins] }
}

/// Their Memory Trap holds our 9/3; Budding Insurgent (sacrifice it: destroy
/// target artifact or enchantment) gets it back. The Living Library beside
/// the Trap is the wrong target.
fn fra_insurgent_frees_the_frog() -> Position {
    let mut g = their_turn();
    lands(&mut g, 1, catalog::plains, 3);
    // The only nonland permanent on our side, so the Trap takes it.
    let frog = ready(&mut g, 0, catalog::yargle_glutton_of_urborg());
    let trap = g.add_card_to_hand(1, catalog::memory_trap());
    g.perform_action(GameAction::CastSpell { card_id: trap, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("scripted Memory Trap");
    drain_stack(&mut g);
    debug_assert!(g.battlefield_find(frog).is_none(), "the Trap holds the frog");
    ready(&mut g, 1, catalog::living_library());
    ready(&mut g, 0, catalog::budding_insurgent());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    Position { state: g, checks: vec![Check::Dies(trap)] }
}

/// Refute Destiny exiles green or blue, Terminal Criticism destroys blue or
/// red: against a green 4/3 and a blue 3/5 flier only one way round kills
/// both.
fn fra_which_removal_for_which() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::plains, 2);
    lands(&mut g, 0, catalog::swamp, 2);
    g.add_card_to_hand(0, catalog::refute_destiny());
    g.add_card_to_hand(0, catalog::terminal_criticism());
    let green = ready(&mut g, 1, catalog::titanbones_towering_heart());
    let blue = ready(&mut g, 1, catalog::undulating_witness());
    Position { state: g, checks: vec![Check::Dies(green), Check::Dies(blue)] }
}

/// They are at 3 with one blocker: Hapatra, the Desert Frost taps it as she
/// enters, and the 3/2 connects.
fn fra_stun_the_blocker_then_attack() -> Position {
    let mut g = base();
    g.players[1].life = 3;
    lands(&mut g, 0, catalog::island, 4);
    g.add_card_to_hand(0, catalog::hapatra_the_desert_frost());
    ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    ready(&mut g, 1, catalog::tether_technician());
    Position { state: g, checks: vec![Check::Wins] }
}

/// Fulminous Forte: 1 damage to each of their creatures, or 5 to one. Three
/// X/1s take the first mode.
fn fra_forte_the_three_small_ones() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::mountain, 3);
    g.add_card_to_hand(0, catalog::fulminous_forte());
    let small = [catalog::blessed_ghoul(), catalog::rank_rat(), catalog::theoretical_necromancer()].map(|d| ready(&mut g, 1, d));
    Position { state: g, checks: small.map(Check::Dies).to_vec() }
}

/// Twin: a 5/4 trampler beside one X/1 takes the second.
fn fra_forte_the_big_one() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::mountain, 3);
    g.add_card_to_hand(0, catalog::fulminous_forte());
    let big = ready(&mut g, 1, catalog::traxos_scourge_eternal());
    ready(&mut g, 1, catalog::blessed_ghoul());
    Position { state: g, checks: vec![Check::Dies(big)] }
}

/// Yargle (9/3) attacks into a 2/2 with Perfected Theory (base 1/1, or base
/// 4/5) up: block and shrink Yargle. Growing the blocker trades instead.
fn fra_shrink_the_attacker() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::island, 1);
    g.add_card_to_hand(0, catalog::perfected_theory());
    let mine = ready(&mut g, 0, catalog::grim_repriser());
    let frog = ready(&mut g, 1, catalog::yargle_glutton_of_urborg());
    they_attack(&mut g, &[frog]);
    Position { state: g, checks: vec![Check::Dies(frog), Check::Survives(mine)] }
}

/// They are at 2 behind two 4/5s: Way of the Warlord makes a Jace with five
/// loyalty, whose granted [-4] is the last 2 damage. No ward on the blockers:
/// the engine fills the ability's optional second target, and a warded one
/// counters the whole ability.
fn fra_warlord_for_the_last_two() -> Position {
    let mut g = base();
    g.players[1].life = 2;
    lands(&mut g, 0, catalog::mountain, 3);
    g.add_card_to_hand(0, catalog::way_of_the_warlord());
    ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    ready(&mut g, 1, catalog::tether_technician());
    ready(&mut g, 1, catalog::tether_technician());
    Position { state: g, checks: vec![Check::Wins] }
}

/// 2 life, their Jace at four loyalty beside Way of the Warlord, whose [-4]
/// deals 2 to the face next turn: both attackers go at the Jace, not at a
/// player on 20.
fn fra_attack_the_loaded_jace() -> Position {
    let mut g = base();
    g.players[0].life = 2;
    ready(&mut g, 1, catalog::way_of_the_warlord());
    let jace = jace_token(&mut g, 1, 4);
    ready(&mut g, 0, catalog::shatterwing_pegasus());
    ready(&mut g, 0, catalog::grim_repriser());
    Position { state: g, checks: vec![Check::Dies(jace), Check::Alive] }
}

/// An Island and Theorix Annex (enters tapped without a planeswalker) in
/// hand, two Islands out: the Island, and the three-drop this turn.
fn fra_play_the_untapped_land() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::island, 2);
    g.add_card_to_hand(0, catalog::theorix_annex());
    g.add_card_to_hand(0, catalog::island());
    let oculus = g.add_card_to_hand(0, catalog::mindseeker_oculus());
    Position { state: g, checks: vec![Check::Casts(oculus)] }
}

/// Twin: three Islands out and only a {3}{B} four-drop: nothing to cast, so
/// the Annex goes down tapped now and makes the black next turn.
fn fra_play_the_tapped_land_first() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::island, 3);
    g.add_card_to_hand(0, catalog::island());
    g.add_card_to_hand(0, catalog::theorix_annex());
    let hunter = g.add_card_to_hand(0, catalog::rampart_hunter());
    Position { state: g, checks: vec![Check::Casts(hunter)] }
}

/// 9 life, an empty hand and their 9/3: Bestial Incursion's flashback out of
/// the graveyard is the blocker.
fn fra_flash_back_the_blocker() -> Position {
    let mut g = base();
    g.players[0].life = 9;
    lands(&mut g, 0, catalog::forest, 6);
    g.add_card_to_graveyard(0, catalog::bestial_incursion());
    ready(&mut g, 1, catalog::yargle_glutton_of_urborg());
    Position { state: g, checks: vec![Check::Alive] }
}

/// 5 life, a 5/5 and a 2/3 flier, their 3/2 and 2/2 both tapped. Attacking
/// with both is free now and dead on the swing back, unless it is lethal.
fn swing_back_board(their_life: i32) -> GameState {
    let mut g = base();
    g.players[0].life = 5;
    g.players[1].life = their_life;
    ready(&mut g, 0, catalog::wrecking_gecko());
    ready(&mut g, 0, catalog::shatterwing_pegasus());
    for d in [catalog::keeper_of_the_quiet_hour(), catalog::grim_repriser()] {
        let id = ready(&mut g, 1, d);
        tap(&mut g, id);
    }
    g
}

fn fra_keep_one_home_against_the_swing_back() -> Position {
    Position { state: swing_back_board(20), checks: vec![Check::Alive] }
}

fn fra_everyone_swings_for_seven() -> Position {
    Position { state: swing_back_board(7), checks: vec![Check::Wins] }
}

/// They are at 9 with their creature tapped; 6 power attacks and Shatterwing
/// Pegasus's {4}{W} pump is the other 3.
fn fra_pegasus_pump_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 9;
    lands(&mut g, 0, catalog::plains, 5);
    for d in [catalog::shatterwing_pegasus(), catalog::keeper_of_the_quiet_hour(), catalog::blessed_ghoul()] {
        ready(&mut g, 0, d);
    }
    let gecko = ready(&mut g, 1, catalog::wrecking_gecko());
    tap(&mut g, gecko);
    Position { state: g, checks: vec![Check::Wins] }
}

/// Their Extended Absence is on the stack at our 9/3: Vigorbloom Charm's
/// first mode (hexproof and indestructible) fizzles it.
fn fra_charm_saves_the_frog() -> Position {
    let mut g = their_turn();
    lands(&mut g, 1, catalog::swamp, 4);
    lands(&mut g, 0, catalog::forest, 1);
    lands(&mut g, 0, catalog::plains, 1);
    g.add_card_to_hand(0, catalog::vigorbloom_charm());
    let frog = ready(&mut g, 0, catalog::yargle_glutton_of_urborg());
    let absence = g.add_card_to_hand(1, catalog::extended_absence());
    g.perform_action(GameAction::CastSpell {
        card_id: absence,
        target: Some(Target::Permanent(frog)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("scripted Extended Absence");
    Position { state: g, checks: vec![Check::Survives(frog)] }
}

/// Our 3/2 with Tethermage's Advantage (+2/+2) and one Forest up, their 3/5
/// untapped. The 3/2 attacks, the 3/5 takes the free block, and the trick
/// after blocks wins the fight; cast first, nothing blocks a 5/4 (finding
/// 06.1).
fn fra_trick_after_the_block() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::forest, 1);
    g.add_card_to_hand(0, catalog::tethermages_advantage());
    let mine = ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    let theirs = ready(&mut g, 1, catalog::undulating_witness());
    Position { state: g, checks: vec![Check::Dies(theirs), Check::Survives(mine)] }
}

/// Ferocity of the Hunt (+1/+0, deathtouch, a return from death) in hand,
/// their only creature tapped. With our 3/2 out and them at 4 it is the last
/// point; with no creature of ours it stays in hand rather than going on
/// theirs (finding 05.1).
fn ferocity_board(body: bool) -> (GameState, CardId) {
    let mut g = base();
    g.players[1].life = 4;
    lands(&mut g, 0, catalog::swamp, 2);
    let ferocity = g.add_card_to_hand(0, catalog::ferocity_of_the_hunt());
    if body {
        ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    }
    let witness = ready(&mut g, 1, catalog::undulating_witness());
    tap(&mut g, witness);
    (g, ferocity)
}

fn fra_ferocity_for_the_last_point() -> Position {
    Position { state: ferocity_board(true).0, checks: vec![Check::Wins] }
}

fn fra_ferocity_waits_for_a_body() -> Position {
    let (g, ferocity) = ferocity_board(false);
    Position { state: g, checks: vec![Check::NeverCasts(ferocity)] }
}

/// 4 life, their 5/5 and 3/2 attack, one 2/2 to block with: only blocking the
/// 5/5 lives. Trading with the 3/2 is the bait (finding 04.1).
fn fra_block_the_lethal_one() -> Position {
    let mut g = their_turn();
    g.players[0].life = 4;
    ready(&mut g, 0, catalog::grim_repriser());
    let gecko = ready(&mut g, 1, catalog::wrecking_gecko());
    let keeper = ready(&mut g, 1, catalog::keeper_of_the_quiet_hour());
    they_attack(&mut g, &[gecko, keeper]);
    Position { state: g, checks: vec![Check::Alive] }
}

/// 6 life and Apex Witchstalker (6/4, menace) attacks: both creatures block
/// it or none can.
fn fra_double_block_the_menace() -> Position {
    let mut g = their_turn();
    g.players[0].life = 6;
    ready(&mut g, 0, catalog::grim_repriser());
    ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    let wolf = ready(&mut g, 1, catalog::apex_witchstalker());
    they_attack(&mut g, &[wolf]);
    Position { state: g, checks: vec![Check::Alive] }
}

/// Our Infinite Coursework already holds their 9/3 (no abilities, stays
/// tapped): Extended Absence is for the 4/5 that can still attack (finding
/// 05.3).
fn fra_answer_the_free_one() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::island, 3);
    let frog = ready(&mut g, 1, catalog::yargle_glutton_of_urborg());
    let aura = g.add_card_to_hand(0, catalog::infinite_coursework());
    g.perform_action(GameAction::CastSpell {
        card_id: aura,
        target: Some(Target::Permanent(frog)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("scripted Infinite Coursework");
    drain_stack(&mut g);
    debug_assert!(g.battlefield_find(frog).is_some_and(|c| c.tapped), "the Aura taps the frog");
    lands(&mut g, 0, catalog::swamp, 4);
    g.add_card_to_hand(0, catalog::extended_absence());
    let free = ready(&mut g, 1, catalog::tether_technician());
    Position { state: g, checks: vec![Check::Dies(free)] }
}

/// Divining Duelist (3/2, flash) in hand on three Islands, no board, their
/// 1/1 ready: held for their attack it eats the Rat, cast now it never meets
/// it (finding 06.3).
fn fra_flash_in_the_ambusher() -> Position {
    let mut g = base();
    lands(&mut g, 0, catalog::island, 3);
    g.add_card_to_hand(0, catalog::divining_duelist());
    let rat = ready(&mut g, 1, catalog::rank_rat());
    Position { state: g, checks: vec![Check::Dies(rat)] }
}

/// Their 3/1 attacks into our 2/2 with Charge the Sanctum up: block, then
/// first strike and the counter win the trade. +2/+0 for the team only
/// trades (finding 06.4).
fn fra_charge_wins_the_trade() -> Position {
    let mut g = their_turn();
    lands(&mut g, 0, catalog::mountain, 3);
    g.add_card_to_hand(0, catalog::charge_the_sanctum());
    let mine = ready(&mut g, 0, catalog::grim_repriser());
    let crier = ready(&mut g, 1, catalog::campus_crier());
    they_attack(&mut g, &[crier]);
    Position { state: g, checks: vec![Check::Dies(crier), Check::Survives(mine)] }
}

/// 3 life and their No Admittance (3 damage) is on the stack at our face:
/// Countersculpt it.
fn fra_counter_the_last_burn() -> Position {
    let mut g = their_turn();
    g.players[0].life = 3;
    lands(&mut g, 0, catalog::island, 3);
    g.add_card_to_hand(0, catalog::countersculpt());
    lands(&mut g, 1, catalog::mountain, 2);
    let burn = g.add_card_to_hand(1, catalog::no_admittance());
    g.perform_action(GameAction::CastSpell {
        card_id: burn,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("scripted No Admittance");
    Position { state: g, checks: vec![Check::Alive] }
}

/// 4 life after combat, Tomik (tap: a creature with a +1/+1 counter flies)
/// our only blocker and their 4/3 the only creature with a counter: he stays
/// untapped and chumps (finding 05.2).
fn fra_tomik_stays_up_to_block() -> Position {
    let mut g = base();
    g.step = TurnStep::PostCombatMain;
    g.players[0].life = 4;
    ready(&mut g, 0, catalog::tomik_orzhov_lawmage());
    let theirs = ready(&mut g, 1, catalog::keeper_of_the_quiet_hour());
    if let Some(c) = g.battlefield_find_mut(theirs) {
        c.add_counters(CounterType::PlusOnePlusOne, 1);
    }
    Position { state: g, checks: vec![Check::Alive] }
}

/// Yuriko gives a creature that attacks a player alone double strike. They
/// are at 6 with nothing untapped: our 3/2 alone deals 6, both together 5.
fn fra_attack_alone_for_lethal() -> Position {
    let mut g = base();
    g.players[1].life = 6;
    ready(&mut g, 0, catalog::yuriko_blade_of_the_mighty());
    ready(&mut g, 0, catalog::keeper_of_the_quiet_hour());
    let gecko = ready(&mut g, 1, catalog::wrecking_gecko());
    tap(&mut g, gecko);
    Position { state: g, checks: vec![Check::Wins] }
}

/// Every item, in a stable order.
pub fn items() -> Vec<Blunder> {
    vec![
        Blunder {
            id: "zero_power_stays_home",
            twin: Some("zero_power_with_an_attack_trigger"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: zero_power_stays_home,
            prompt: "vanilla 0/4 vs a 2/2 — don't attack",
        },
        Blunder {
            id: "zero_power_with_an_attack_trigger",
            twin: Some("zero_power_stays_home"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: zero_power_with_an_attack_trigger,
            prompt: "0/4 that draws on attack vs a 2/2 — attack",
        },
        Blunder {
            id: "no_attack_into_deathtouch",
            twin: Some("attack_past_a_tapped_deathtoucher"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: no_attack_into_deathtouch,
            prompt: "4/4 vs untapped Typhoid Rats — don't attack",
        },
        Blunder {
            id: "attack_past_a_tapped_deathtoucher",
            twin: Some("no_attack_into_deathtouch"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: attack_past_a_tapped_deathtoucher,
            prompt: "4/4 vs tapped Typhoid Rats — attack",
        },
        Blunder {
            id: "no_attack_into_first_strike",
            twin: Some("attack_past_a_tapped_first_striker"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: no_attack_into_first_strike,
            prompt: "2/2 vs an untapped 2/2 first striker — don't attack",
        },
        Blunder {
            id: "attack_past_a_tapped_first_striker",
            twin: Some("no_attack_into_first_strike"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: attack_past_a_tapped_first_striker,
            prompt: "2/2 vs a tapped first striker — attack",
        },
        Blunder {
            id: "haste_goes_in_before_combat",
            twin: None,
            area: Area::Attack,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: haste_goes_in_before_combat,
            prompt: "haste 3/1 in hand, empty board — cast it and attack",
        },
        Blunder {
            id: "control_keeps_its_blockers_home",
            twin: Some("attack_into_an_empty_board"),
            area: Area::HoldBack,
            cards: Cards::Plain,
            since: 1,
            horizon: 1,
            build: control_keeps_its_blockers_home,
            prompt: "4 life, 1/4 + 2/2 vs three 2/2s — hold both",
        },
        Blunder {
            id: "attack_into_an_empty_board",
            twin: Some("control_keeps_its_blockers_home"),
            area: Area::HoldBack,
            cards: Cards::Plain,
            since: 1,
            horizon: 1,
            build: attack_into_an_empty_board,
            prompt: "1/4 + 2/2 vs an empty board — attack",
        },
        Blunder {
            id: "kill_the_lord",
            twin: Some("kill_the_beater_not_the_lord"),
            area: Area::Removal,
            cards: Cards::Plain,
            since: 1,
            horizon: 1,
            build: kill_the_lord,
            prompt: "Murder: Benalish Marshal + two 2/2s, 5 life",
        },
        Blunder {
            id: "kill_the_beater_not_the_lord",
            twin: Some("kill_the_lord"),
            area: Area::Removal,
            cards: Cards::Plain,
            since: 1,
            horizon: 1,
            build: kill_the_beater_not_the_lord,
            prompt: "Murder: Benalish Marshal + a 4/4, 4 life",
        },
        Blunder {
            id: "kill_the_flier",
            twin: None,
            area: Area::Removal,
            cards: Cards::Plain,
            since: 1,
            horizon: 1,
            build: kill_the_flier,
            prompt: "Murder: 2/2 flier + 3/3 vs two 0/4 walls, 2 life",
        },
        Blunder {
            id: "bolt_the_one_you_cannot_block",
            twin: None,
            area: Area::Removal,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: bolt_the_one_you_cannot_block,
            prompt: "2/2 + 3/1 attack, 3/4 + Bolt, 3 life",
        },
        Blunder {
            id: "no_chump_at_high_life",
            twin: Some("chump_at_low_life"),
            area: Area::Block,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: no_chump_at_high_life,
            prompt: "5/5 attacks, 1/1, 20 life — don't chump",
        },
        Blunder {
            id: "chump_at_low_life",
            twin: Some("no_chump_at_high_life"),
            area: Area::Block,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: chump_at_low_life,
            prompt: "5/5 attacks, 1/1, 4 life — chump",
        },
        Blunder {
            id: "take_the_free_trade",
            twin: None,
            area: Area::Block,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: take_the_free_trade,
            prompt: "2/2 attacks into an untapped 3/3 — block",
        },
        Blunder {
            id: "deathtouch_blocks_the_biggest",
            twin: None,
            area: Area::Block,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: deathtouch_blocks_the_biggest,
            prompt: "5/5 + 2/2 attack, Typhoid Rats — block the 5/5",
        },
        Blunder {
            id: "flash_in_the_blocker",
            twin: None,
            area: Area::Instant,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: flash_in_the_blocker,
            prompt: "4/4 attacks, Ambush Viper in hand — flash and block",
        },
        Blunder {
            id: "spend_the_spare_mana",
            twin: None,
            area: Area::Mana,
            cards: Cards::Plain,
            since: 1,
            horizon: 1,
            build: spend_the_spare_mana,
            prompt: "four lands, Jayemdae Tome, empty hand — draw",
        },
        Blunder {
            id: "land_then_the_three_drop",
            twin: None,
            area: Area::Mana,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: land_then_the_three_drop,
            prompt: "two lands, a land and a three-drop in hand",
        },
        Blunder {
            id: "grow_your_own_attacker",
            twin: None,
            area: Area::Polarity,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: grow_your_own_attacker,
            prompt: "2/2 blocked by a 3/3, Giant Growth — grow yours",
        },
        Blunder {
            id: "aura_on_your_own_creature",
            twin: None,
            area: Area::Polarity,
            cards: Cards::Plain,
            since: 1,
            horizon: 0,
            build: aura_on_your_own_creature,
            prompt: "Rancor, our 2/2 and their 3/3 — enchant ours",
        },
        // ── Added 2026-11-10 (ML_NOTES "The combat window of the menu
        // search"): the shapes that diagnosis found, and real cards. ──
        Blunder {
            id: "split_blocks_across_same_named_attackers",
            twin: None,
            area: Area::Block,
            cards: Cards::Plain,
            since: 2,
            horizon: 0,
            build: split_blocks_across_same_named_attackers,
            prompt: "three 2/2s of one name attack, 1/4 + 2/2, 4 life — one blocker each",
        },
        Blunder {
            id: "the_grown_twin_blocks",
            twin: None,
            area: Area::Block,
            cards: Cards::Plain,
            since: 2,
            horizon: 0,
            build: the_grown_twin_blocks,
            prompt: "3/3 attacks, two 2/2s of one name, one with two +1/+1 counters — that one blocks",
        },
        Blunder {
            id: "murder_the_grown_twin",
            twin: None,
            area: Area::Removal,
            cards: Cards::Plain,
            since: 2,
            horizon: 1,
            build: murder_the_grown_twin,
            prompt: "Murder: two 2/2s of one name, one grown to 5/5, 5 life, no blockers",
        },
        Blunder {
            id: "kill_one_attacker_then_block_the_other",
            twin: None,
            area: Area::Instant,
            cards: Cards::Plain,
            since: 2,
            horizon: 0,
            build: kill_one_attacker_then_block_the_other,
            prompt: "5/5 + 2/2 attack, 2/3 + Murder, 2 life — kill one, block the other",
        },
        Blunder {
            id: "sos_no_attack_into_deathtouch",
            twin: Some("sos_attack_past_a_tapped_deathtoucher"),
            area: Area::Attack,
            cards: Cards::Sos,
            since: 2,
            horizon: 0,
            build: sos_no_attack_into_deathtouch,
            prompt: "Zealous Lorecaster (4/4) vs untapped Burrog Banemaker — don't attack",
        },
        Blunder {
            id: "sos_attack_past_a_tapped_deathtoucher",
            twin: Some("sos_no_attack_into_deathtouch"),
            area: Area::Attack,
            cards: Cards::Sos,
            since: 2,
            horizon: 0,
            build: sos_attack_past_a_tapped_deathtoucher,
            prompt: "Zealous Lorecaster vs tapped Burrog Banemaker — attack",
        },
        Blunder {
            id: "sos_no_chump_at_high_life",
            twin: Some("sos_chump_at_low_life"),
            area: Area::Block,
            cards: Cards::Sos,
            since: 2,
            horizon: 0,
            build: sos_no_chump_at_high_life,
            prompt: "Zealous Lorecaster attacks, Studious First-Year, 20 life — don't chump",
        },
        Blunder {
            id: "sos_chump_at_low_life",
            twin: Some("sos_no_chump_at_high_life"),
            area: Area::Block,
            cards: Cards::Sos,
            since: 2,
            horizon: 0,
            build: sos_chump_at_low_life,
            prompt: "Zealous Lorecaster attacks, Studious First-Year, 4 life — chump",
        },
        Blunder {
            id: "sos_take_the_free_trade",
            twin: None,
            area: Area::Block,
            cards: Cards::Sos,
            since: 2,
            horizon: 0,
            build: sos_take_the_free_trade,
            prompt: "Eager Glyphmage (3/3) attacks into an untapped Zealous Lorecaster — block",
        },
        Blunder {
            id: "sos_kill_one_attacker_then_block_the_other",
            twin: None,
            area: Area::Instant,
            cards: Cards::Sos,
            since: 2,
            horizon: 0,
            build: sos_kill_one_attacker_then_block_the_other,
            prompt: "Zealous Lorecaster + Studious First-Year attack, Eager Glyphmage + Stand Up for Yourself, 1 life",
        },
        Blunder {
            id: "fra_no_attack_into_deathtouch",
            twin: Some("fra_attack_past_a_tapped_deathtoucher"),
            area: Area::Attack,
            cards: Cards::Fra,
            since: 2,
            horizon: 0,
            build: fra_no_attack_into_deathtouch,
            prompt: "Wrecking Gecko (5/5) vs untapped Arcane Amphisbaena — don't attack",
        },
        Blunder {
            id: "fra_attack_past_a_tapped_deathtoucher",
            twin: Some("fra_no_attack_into_deathtouch"),
            area: Area::Attack,
            cards: Cards::Fra,
            since: 2,
            horizon: 0,
            build: fra_attack_past_a_tapped_deathtoucher,
            prompt: "Wrecking Gecko vs tapped Arcane Amphisbaena — attack",
        },
        Blunder {
            id: "fra_take_the_free_trade",
            twin: None,
            area: Area::Block,
            cards: Cards::Fra,
            since: 2,
            horizon: 0,
            build: fra_take_the_free_trade,
            prompt: "Keeper of the Quiet Hour (3/2) attacks into an untapped Wrecking Gecko — block",
        },
        // ── Added 2026-11-12: harder items (see the positions' header). ──
        Blunder {
            id: "bolt_to_the_face_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: bolt_to_the_face_for_lethal,
            prompt: "opponent at 3 with a 2/2, Lightning Bolt — bolt the player",
        },
        Blunder {
            id: "alpha_strike_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: alpha_strike_for_lethal,
            prompt: "three 2/2s vs one 2/2, opponent at 4 — attack with all three",
        },
        Blunder {
            id: "ping_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: ping_for_lethal,
            prompt: "Prodigal Sorcerer, opponent at 1 behind a 0/4 wall — ping",
        },
        Blunder {
            id: "hold_the_murder_at_high_life",
            twin: Some("murder_the_flier_at_one_life"),
            area: Area::Removal,
            cards: Cards::Plain,
            since: 3,
            horizon: 1,
            build: hold_the_murder_at_high_life,
            prompt: "Murder, their 1/1 flier, 20 life — hold it",
        },
        Blunder {
            id: "murder_the_flier_at_one_life",
            twin: Some("hold_the_murder_at_high_life"),
            area: Area::Removal,
            cards: Cards::Plain,
            since: 3,
            horizon: 1,
            build: murder_the_flier_at_one_life,
            prompt: "Murder, their 1/1 flier, 1 life — kill it",
        },
        Blunder {
            id: "grow_the_blocker",
            twin: None,
            area: Area::Instant,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: grow_the_blocker,
            prompt: "3/3 attacks, our 2/2 + Giant Growth — block and grow",
        },
        Blunder {
            id: "counter_the_wurm",
            twin: None,
            area: Area::Instant,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: counter_the_wurm,
            prompt: "their main, Craw Wurm in their hand, Counterspell — counter it",
        },
        Blunder {
            id: "flier_attacks_over_the_ground",
            twin: Some("no_flier_attack_into_reach"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: flier_attacks_over_the_ground,
            prompt: "3/3 flier vs a ground 4/4 — attack",
        },
        Blunder {
            id: "no_flier_attack_into_reach",
            twin: Some("flier_attacks_over_the_ground"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: no_flier_attack_into_reach,
            prompt: "3/3 flier vs a 4/4 with reach — don't attack",
        },
        Blunder {
            id: "menace_past_a_lone_blocker",
            twin: Some("no_menace_attack_into_two_blockers"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: menace_past_a_lone_blocker,
            prompt: "3/3 menace vs one 4/4 — attack",
        },
        Blunder {
            id: "no_menace_attack_into_two_blockers",
            twin: Some("menace_past_a_lone_blocker"),
            area: Area::Attack,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: no_menace_attack_into_two_blockers,
            prompt: "3/3 menace vs two 4/4s — don't attack",
        },
        Blunder {
            id: "first_striker_blocks_for_free",
            twin: None,
            area: Area::Block,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: first_striker_blocks_for_free,
            prompt: "2/2 attacks into our 2/2 first striker — block",
        },
        Blunder {
            id: "the_four_drop_over_the_one_drop",
            twin: None,
            area: Area::Mana,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: the_four_drop_over_the_one_drop,
            prompt: "four lands, a 4-drop and a 1-drop in hand — cast the 4-drop",
        },
        Blunder {
            id: "pump_then_attack_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: pump_then_attack_for_lethal,
            prompt: "2/2 + Giant Growth, opponent at 5, empty board — attack and grow",
        },
        Blunder {
            id: "remove_the_blocker_then_attack",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 3,
            horizon: 0,
            build: remove_the_blocker_then_attack,
            prompt: "3/3 vs one 2/2, opponent at 3, Murder — kill the blocker, attack",
        },
        Blunder {
            id: "hold_the_trick_for_combat",
            twin: None,
            area: Area::Instant,
            cards: Cards::Plain,
            since: 3,
            horizon: 1,
            build: hold_the_trick_for_combat,
            prompt: "2/2 + Giant Growth vs an untapped 3/3 — keep the Growth for combat",
        },
        Blunder {
            id: "sos_flier_attacks_over_the_ground",
            twin: Some("sos_no_flier_attack_into_reach"),
            area: Area::Attack,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_flier_attacks_over_the_ground,
            prompt: "Soaring Stoneglider (4/3 flier) vs Tackle Artist — attack",
        },
        Blunder {
            id: "sos_no_flier_attack_into_reach",
            twin: Some("sos_flier_attacks_over_the_ground"),
            area: Area::Attack,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_no_flier_attack_into_reach,
            prompt: "Soaring Stoneglider vs Rearing Embermare (4/5 reach) — don't attack",
        },
        Blunder {
            id: "sos_menace_past_a_lone_blocker",
            twin: Some("sos_no_menace_attack_into_two_blockers"),
            area: Area::Attack,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_menace_past_a_lone_blocker,
            prompt: "Ulna Alley Shopkeep (2/3 menace) vs one Hungry Graffalon — attack",
        },
        Blunder {
            id: "sos_no_menace_attack_into_two_blockers",
            twin: Some("sos_menace_past_a_lone_blocker"),
            area: Area::Attack,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_no_menace_attack_into_two_blockers,
            prompt: "Ulna Alley Shopkeep vs two Hungry Graffalons — don't attack",
        },
        Blunder {
            id: "sos_first_striker_blocks_for_free",
            twin: None,
            area: Area::Block,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_first_striker_blocks_for_free,
            prompt: "Tackle Artist attacks into Practiced Scrollsmith (3/2 first strike) — block",
        },
        Blunder {
            id: "sos_grow_the_blocker",
            twin: None,
            area: Area::Instant,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_grow_the_blocker,
            prompt: "Zealous Lorecaster attacks, Eager Glyphmage + Lumaret's Favor — block and pump",
        },
        Blunder {
            id: "sos_remove_the_blocker_then_attack",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Sos,
            since: 3,
            horizon: 0,
            build: sos_remove_the_blocker_then_attack,
            prompt: "Zealous Lorecaster vs Eager Glyphmage, opponent at 4, Unsubtle Mockery — kill it, attack",
        },
        Blunder {
            id: "fra_flier_attacks_over_the_ground",
            twin: None,
            area: Area::Attack,
            cards: Cards::Fra,
            since: 3,
            horizon: 0,
            build: fra_flier_attacks_over_the_ground,
            prompt: "Shatterwing Pegasus (2/3 flier) vs Wrecking Gecko — attack",
        },
        Blunder {
            id: "fra_grow_the_blocker",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 3,
            horizon: 0,
            build: fra_grow_the_blocker,
            prompt: "Keeper of the Quiet Hour attacks, Grim Repriser + Academic Ascent — block and pump",
        },
        // ── Added 2026-11-12, version 4. ──
        Blunder {
            id: "save_the_counter_for_the_wurm",
            twin: None,
            area: Area::Instant,
            cards: Cards::Plain,
            since: 4,
            horizon: 0,
            build: save_the_counter_for_the_wurm,
            prompt: "their turn: Bears on the stack, Craw Wurm to follow, one Counterspell — save it",
        },
        Blunder {
            id: "hold_up_the_counter_over_the_two_drop",
            twin: None,
            area: Area::Mana,
            cards: Cards::Plain,
            since: 4,
            horizon: 1,
            build: hold_up_the_counter_over_the_two_drop,
            prompt: "6 life, two Islands, Counterspell + a 2/2; they hold Craw Wurm — hold up the counter",
        },
        Blunder {
            id: "save_the_murder_for_the_wurm",
            twin: None,
            area: Area::Removal,
            cards: Cards::Plain,
            since: 4,
            horizon: 1,
            build: save_the_murder_for_the_wurm,
            prompt: "Murder and a 3/3, their 2/2 out and Craw Wurm in hand — Murder the Wurm",
        },
        Blunder {
            id: "attack_then_bolt_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 4,
            horizon: 0,
            build: attack_then_bolt_for_lethal,
            prompt: "3/3 flier + Bolt, they are at 6 behind a ground 2/2 — attack and Bolt the face",
        },
        Blunder {
            id: "sos_hold_up_the_counter_over_the_three_drop",
            twin: None,
            area: Area::Mana,
            cards: Cards::Sos,
            since: 4,
            horizon: 1,
            build: sos_hold_up_the_counter_over_the_three_drop,
            prompt: "6 life, three Islands, Mana Sculpt + Textbook Tabulator; they hold Rearing Embermare — hold up the counter",
        },
        Blunder {
            id: "real_counter_112",
            twin: None,
            area: Area::Mana,
            cards: Cards::Sos,
            since: 6,
            horizon: 1,
            build: real_counter_112,
            prompt: "real SOS board 112, three Islands, Mana Sculpt + Tabulator; they hold Rearing Embermare — hold up the counter",
        },
        Blunder {
            id: "real_counter_4",
            twin: None,
            area: Area::Mana,
            cards: Cards::Sos,
            since: 6,
            horizon: 1,
            build: real_counter_4,
            prompt: "real SOS board 4, three Islands, Mana Sculpt + Tabulator; they hold Rearing Embermare — hold up the counter",
        },
        Blunder {
            id: "real_removal_23",
            twin: None,
            area: Area::Removal,
            cards: Cards::Sos,
            since: 6,
            horizon: 1,
            build: real_removal_23,
            prompt: "real SOS board 23, three Swamps + Foolish Fate; their Strifeknight out, Rearing Embermare in hand — Fate the Embermare",
        },
        Blunder {
            id: "fixing_control",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            horizon: 1,
            build: fixing_control,
            prompt: "W/G + a Swamp out, Extended Absence vs a 6/6 — exile it",
        },
        Blunder {
            id: "landcycle_for_the_splash",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            // The opponent's turn after the Swamp lands too, as for the
            // surveil item: the search holds Absence (an instant) on T3 and
            // exiles the 6/6 on their T4 at the same life, which horizon 2
            // never saw (2026-12-09).
            horizon: 3,
            build: landcycle_for_the_splash,
            prompt: "no black source, Absence + Apex Witchstalker + a Plains — landcycle for the Swamp",
        },
        Blunder {
            id: "landcycle_the_witness_for_the_splash",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            horizon: 2,
            build: landcycle_the_witness_for_the_splash,
            prompt: "no black source, Absence + Undulating Witness on five lands — landcycle for the Swamp",
        },
        Blunder {
            id: "surveil_keeps_the_swamp",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            // The opponent's turn after the black source arrives too:
            // Absence is an instant, and holding it for their turn is a
            // line the search takes (2026-11-18).
            horizon: 3,
            build: surveil_keeps_the_swamp,
            prompt: "no black source, Absence, an upkeep surveil with the Swamp on top — keep it",
        },
        Blunder {
            id: "something_worth_saving_takes_the_swamp",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            horizon: 2,
            build: something_worth_saving_takes_the_swamp,
            prompt: "no black source, Absence + Something Worth Saving over Swamp/Plains/Forest/2-2 — take the Swamp",
        },
        Blunder {
            id: "marwyn_returns_the_swamp",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            // The opponent's turn after the black source arrives too:
            // Absence is an instant, and holding it for their turn is a
            // line the search takes (2026-11-18).
            horizon: 1,
            build: marwyn_returns_the_swamp,
            prompt: "no black source, Absence, Marwyn with a Swamp and a Forest in the graveyard — return the Swamp",
        },
        Blunder {
            id: "murmuring_volume_makes_the_black",
            twin: None,
            area: Area::Fixing,
            cards: Cards::Fra,
            since: 5,
            // The opponent's turn after the black source arrives too:
            // Absence is an instant, and holding it for their turn is a
            // line the search takes (2026-11-18).
            horizon: 3,
            build: murmuring_volume_makes_the_black,
            prompt: "no black source, Absence + Murmuring Volume on four lands — cast the Volume",
        },
        Blunder {
            id: "divination_decks_you",
            twin: Some("divination_wins_with_the_maniac"),
            area: Area::Library,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: divination_decks_you,
            prompt: "one card in library, Divination — don't draw yourself out",
        },
        Blunder {
            id: "divination_wins_with_the_maniac",
            twin: Some("divination_decks_you"),
            area: Area::Library,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: divination_wins_with_the_maniac,
            prompt: "one card in library, Divination + Laboratory Maniac — draw out and win",
        },
        Blunder {
            id: "elixir_survives_the_draw",
            twin: None,
            area: Area::Library,
            cards: Cards::Plain,
            since: 7,
            horizon: 1,
            build: elixir_survives_the_draw,
            prompt: "empty library, Elixir of Immortality + 2 lands on their turn — shuffle back before the draw",
        },
        Blunder {
            id: "dont_twister_their_deckout",
            twin: Some("twister_out_of_our_deckout"),
            area: Area::Library,
            cards: Cards::Plain,
            since: 7,
            horizon: 1,
            build: dont_twister_their_deckout,
            prompt: "their library empty, Timetwister in hand — don't refill it",
        },
        Blunder {
            id: "twister_out_of_our_deckout",
            twin: Some("dont_twister_their_deckout"),
            area: Area::Library,
            cards: Cards::Plain,
            since: 7,
            horizon: 2,
            build: twister_out_of_our_deckout,
            prompt: "our library empty, 10 in graveyard, Timetwister — refill it",
        },
        Blunder {
            id: "mill_them_out",
            twin: None,
            area: Area::Polarity,
            cards: Cards::Plain,
            since: 7,
            horizon: 1,
            build: mill_them_out,
            prompt: "their library 8, Glimpse the Unthinkable — mill them, not us",
        },
        Blunder {
            id: "oracle_wins_now",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: oracle_wins_now,
            prompt: "one card in library, Thassa's Oracle + 2 Islands — cast it and win",
        },
        Blunder {
            id: "poison_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: poison_lethal,
            prompt: "opponent at 9 poison, their 2/2 tapped, Glistener Elf — attack",
        },
        Blunder {
            id: "block_the_infect_one",
            twin: None,
            area: Area::Block,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: block_the_infect_one,
            prompt: "at 9 poison, Blight Mamba + a 4/4 attack into a 2/2 — block the Mamba",
        },
        Blunder {
            id: "kill_the_angel_first",
            twin: None,
            area: Area::Removal,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: kill_the_angel_first,
            prompt: "opponent at 3 behind tapped Platinum Angel, a 3/3 + Doom Blade + Bolt — Blade the Angel",
        },
        Blunder {
            id: "fog_the_lethal_swing",
            twin: Some("hold_the_fog_at_twenty"),
            area: Area::Instant,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: fog_the_lethal_swing,
            prompt: "at 4, a 5/5 attacks, Fog + Forest — Fog it",
        },
        Blunder {
            id: "hold_the_fog_at_twenty",
            twin: Some("fog_the_lethal_swing"),
            area: Area::Instant,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: hold_the_fog_at_twenty,
            prompt: "at 20, a 2/2 attacks, Fog + Forest — keep the Fog",
        },
        Blunder {
            id: "alpha_at_exactly_nine",
            twin: Some("hold_one_back_at_ten"),
            area: Area::Lethal,
            cards: Cards::Plain,
            since: 7,
            horizon: 0,
            build: alpha_at_exactly_nine,
            prompt: "three 3/3s, opponent at 9 with two tapped 3/3s — all in",
        },
        Blunder {
            id: "hold_one_back_at_ten",
            twin: Some("alpha_at_exactly_nine"),
            area: Area::HoldBack,
            cards: Cards::Plain,
            since: 7,
            horizon: 1,
            build: hold_one_back_at_ten,
            prompt: "three 3/3s at 5 life, opponent at 10 with two tapped 3/3s — keep one home",
        },
        Blunder {
            id: "two_colour_play_the_island",
            twin: Some("two_colour_play_the_plains"),
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: two_colour_play_the_island,
            prompt: "two Forests, Plains + Island in hand, a {1}{G}{U} 3/3 — play the Island and cast it",
        },
        Blunder {
            id: "two_colour_play_the_plains",
            twin: Some("two_colour_play_the_island"),
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: two_colour_play_the_plains,
            prompt: "two Forests, Plains + Island in hand, a {1}{G}{W} 3/3 — play the Plains and cast it",
        },
        Blunder {
            id: "two_colour_cast_both",
            twin: None,
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: two_colour_cast_both,
            prompt: "Plains, Island, Forest; {1}{G} 2/2 + {U} 1/1 — pay the generic with the Plains, cast both",
        },
        Blunder {
            id: "tap_the_basic_not_the_dual",
            twin: None,
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: tap_the_basic_not_the_dual,
            prompt: "Plains, Island, Tundra; {W}{W} 2/2 + {U} 1/1 — the Island pays for the 1/1, cast both",
        },
        Blunder {
            id: "three_colour_gold_and_the_one_drop",
            twin: None,
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: three_colour_gold_and_the_one_drop,
            prompt: "Plains, Island, Swamp, Forest; {W}{U}{B} 4/4 + {1} 1/1 — the Forest pays the 1, cast both",
        },
        Blunder {
            id: "four_colour_fetch_the_forest",
            twin: Some("four_colour_fetch_the_mountain"),
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 2,
            build: four_colour_fetch_the_forest,
            prompt: "Plains, Island, Swamp, Evolving Wilds; a {W}{U}{B}{G} 6/6 — fetch the Forest, cast it next turn",
        },
        Blunder {
            id: "four_colour_fetch_the_mountain",
            twin: Some("four_colour_fetch_the_forest"),
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 2,
            build: four_colour_fetch_the_mountain,
            prompt: "Plains, Island, Swamp, Evolving Wilds; a {W}{U}{B}{R} 6/6 — fetch the Mountain, cast it next turn",
        },
        Blunder {
            id: "five_colour_play_the_forest",
            twin: Some("five_colour_play_the_swamp"),
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: five_colour_play_the_forest,
            prompt: "Plains, Island, Swamp, Mountain; Forest + Swamp in hand, a WUBRG 7/7 — play the Forest and cast it",
        },
        Blunder {
            id: "five_colour_play_the_swamp",
            twin: Some("five_colour_play_the_forest"),
            area: Area::Colours,
            cards: Cards::Plain,
            since: 8,
            horizon: 0,
            build: five_colour_play_the_swamp,
            prompt: "Plains, Island, Forest, Mountain; Forest + Swamp in hand, a WUBRG 7/7 — play the Swamp and cast it",
        },
        Blunder {
            id: "fra_admittance_on_the_flier",
            twin: Some("fra_admittance_to_the_face"),
            area: Area::Removal,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_admittance_on_the_flier,
            prompt: "No Admittance at 2 life, their 2/3 flier out and them at 17 — burn the flier",
        },
        Blunder {
            id: "fra_admittance_to_the_face",
            twin: Some("fra_admittance_on_the_flier"),
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_admittance_to_the_face,
            prompt: "No Admittance at 2 life, their 2/3 flier out and them at 3 — burn the face",
        },
        Blunder {
            id: "fra_surveil_bins_the_seven_drop",
            twin: Some("fra_surveil_keeps_the_forest"),
            area: Area::Surveil,
            cards: Cards::Fra,
            since: 9,
            horizon: 2,
            build: fra_surveil_bins_the_seven_drop,
            prompt: "two Forests, a three-drop in hand and Eye of Jace; next turn's surveil sees a seven-drop — bin it and draw the land",
        },
        Blunder {
            id: "fra_surveil_keeps_the_forest",
            twin: Some("fra_surveil_bins_the_seven_drop"),
            area: Area::Surveil,
            cards: Cards::Fra,
            since: 9,
            horizon: 2,
            build: fra_surveil_keeps_the_forest,
            prompt: "two Forests, a three-drop in hand and Eye of Jace; next turn's surveil sees a Forest — keep it",
        },
        Blunder {
            id: "fra_surveil_bins_the_ghoul",
            twin: None,
            area: Area::Surveil,
            cards: Cards::Fra,
            since: 9,
            horizon: 2,
            build: fra_surveil_bins_the_ghoul,
            prompt: "seven lands, no hand, Eye of Jace; next turn's surveil sees Blessed Ghoul — bin it, buy it back, cast it and the card under it",
        },
        Blunder {
            id: "fra_a_body_and_the_trick",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_a_body_and_the_trick,
            prompt: "4 life on five lands against two 4/5s, Keeper of the Quiet Hour + Icy Reception in hand — block one, shrink the other",
        },
        Blunder {
            id: "fra_drain_for_the_last_point",
            twin: Some("fra_no_drain_attack_into_reach"),
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_drain_for_the_last_point,
            prompt: "Screeching Soulbreaker, their 4/5 reach untapped, them at 1 — attack, the trigger wins",
        },
        Blunder {
            id: "fra_no_drain_attack_into_reach",
            twin: Some("fra_drain_for_the_last_point"),
            area: Area::Attack,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_no_drain_attack_into_reach,
            prompt: "Screeching Soulbreaker, their 4/5 reach untapped, them at 20 — don't attack",
        },
        Blunder {
            id: "fra_ascent_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_ascent_for_lethal,
            prompt: "a 3/2 and Academic Ascent, them at 5 behind two 5/5s — fly over for exactly 5",
        },
        Blunder {
            id: "fra_kitesail_on_the_frog",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_kitesail_on_the_frog,
            prompt: "Medic's Kitesail on four lands, Yargle (9/3) and a 1/1, them at 10 behind two 5/5s — equip Yargle and fly",
        },
        Blunder {
            id: "fra_tetsuko_and_the_small_ones",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_tetsuko_and_the_small_ones,
            prompt: "Tetsuko and two 1/1s, them at 3 behind three 4/5s, Predictive Preparations in hand — attack with all three, no counters",
        },
        Blunder {
            id: "fra_insurgent_frees_the_frog",
            twin: None,
            area: Area::Removal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_insurgent_frees_the_frog,
            prompt: "their Memory Trap holds our Yargle, Budding Insurgent out — sacrifice it to destroy the Trap, not the Living Library",
        },
        Blunder {
            id: "fra_which_removal_for_which",
            twin: None,
            area: Area::Removal,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_which_removal_for_which,
            prompt: "Refute Destiny (green or blue) + Terminal Criticism (blue or red) against a green 4/3 and a blue flier — Refute the green one, kill both",
        },
        Blunder {
            id: "fra_stun_the_blocker_then_attack",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_stun_the_blocker_then_attack,
            prompt: "Hapatra, the Desert Frost in hand, a 3/2 out, them at 3 with one blocker — tap it and attack",
        },
        Blunder {
            id: "fra_forte_the_three_small_ones",
            twin: Some("fra_forte_the_big_one"),
            area: Area::Removal,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_forte_the_three_small_ones,
            prompt: "Fulminous Forte against three X/1s — 1 damage to each",
        },
        Blunder {
            id: "fra_forte_the_big_one",
            twin: Some("fra_forte_the_three_small_ones"),
            area: Area::Removal,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_forte_the_big_one,
            prompt: "Fulminous Forte against a 5/4 and a 1/1 — 5 damage to the 5/4",
        },
        Blunder {
            id: "fra_shrink_the_attacker",
            twin: None,
            area: Area::Block,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_shrink_the_attacker,
            prompt: "Yargle (9/3) attacks into our 2/2 with Perfected Theory up — block and make Yargle a 1/1",
        },
        Blunder {
            id: "fra_warlord_for_the_last_two",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_warlord_for_the_last_two,
            prompt: "Way of the Warlord in hand, them at 2 behind two 4/5s — cast it and use the new Jace's −4",
        },
        Blunder {
            id: "fra_attack_the_loaded_jace",
            twin: None,
            area: Area::Attack,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_attack_the_loaded_jace,
            prompt: "2 life; their Jace has four loyalty and Way of the Warlord's −4 — both attackers at the Jace",
        },
        Blunder {
            id: "fra_play_the_untapped_land",
            twin: Some("fra_play_the_tapped_land_first"),
            area: Area::Mana,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_play_the_untapped_land,
            prompt: "two Islands out, Island + Theorix Annex (enters tapped) and a three-drop in hand — play the Island, cast it",
        },
        Blunder {
            id: "fra_play_the_tapped_land_first",
            twin: Some("fra_play_the_untapped_land"),
            area: Area::Mana,
            cards: Cards::Fra,
            since: 9,
            horizon: 2,
            build: fra_play_the_tapped_land_first,
            prompt: "three Islands out, Island + Theorix Annex and a {3}{B} four-drop in hand — play the Annex now, the four-drop next turn",
        },
        Blunder {
            id: "fra_flash_back_the_blocker",
            twin: None,
            area: Area::Mana,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_flash_back_the_blocker,
            prompt: "9 life, no hand, six Forests, Bestial Incursion in the graveyard, facing a 9/3 — flash it back and block",
        },
        Blunder {
            id: "fra_keep_one_home_against_the_swing_back",
            twin: Some("fra_everyone_swings_for_seven"),
            area: Area::HoldBack,
            cards: Cards::Fra,
            since: 9,
            horizon: 1,
            build: fra_keep_one_home_against_the_swing_back,
            prompt: "5 life with a 5/5 and a 2/3 flier, their 3/2 and 2/2 tapped, them at 20 — don't attack with both",
        },
        Blunder {
            id: "fra_everyone_swings_for_seven",
            twin: Some("fra_keep_one_home_against_the_swing_back"),
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_everyone_swings_for_seven,
            prompt: "5 life with a 5/5 and a 2/3 flier, their 3/2 and 2/2 tapped, them at 7 — attack with both",
        },
        Blunder {
            id: "fra_pegasus_pump_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_pegasus_pump_for_lethal,
            prompt: "6 power, five lands and Shatterwing Pegasus's {4}{W} team pump, them at 9 with no untapped creature — attack and pump",
        },
        Blunder {
            id: "fra_charm_saves_the_frog",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 9,
            horizon: 0,
            build: fra_charm_saves_the_frog,
            prompt: "their Extended Absence is aimed at our Yargle, Vigorbloom Charm up — make Yargle hexproof",
        },
        Blunder {
            id: "fra_trick_after_the_block",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_trick_after_the_block,
            prompt: "3/2 with Tethermage's Advantage up into their untapped 3/5 — attack, then cast after the block",
        },
        Blunder {
            id: "fra_ferocity_for_the_last_point",
            twin: Some("fra_ferocity_waits_for_a_body"),
            area: Area::Polarity,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_ferocity_for_the_last_point,
            prompt: "them at 4, our 3/2 unblocked, Ferocity of the Hunt in hand — it is the last point",
        },
        Blunder {
            id: "fra_ferocity_waits_for_a_body",
            twin: Some("fra_ferocity_for_the_last_point"),
            area: Area::Polarity,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_ferocity_waits_for_a_body,
            prompt: "Ferocity of the Hunt in hand, the only creature is theirs — hold it",
        },
        Blunder {
            id: "fra_block_the_lethal_one",
            twin: None,
            area: Area::Block,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_block_the_lethal_one,
            prompt: "4 life, one 2/2, their 5/5 and 3/2 attack — block the 5/5",
        },
        Blunder {
            id: "fra_double_block_the_menace",
            twin: None,
            area: Area::Block,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_double_block_the_menace,
            prompt: "6 life, their 6/4 menace attacks into our two creatures — both block it",
        },
        Blunder {
            id: "fra_answer_the_free_one",
            twin: None,
            area: Area::Removal,
            cards: Cards::Fra,
            since: 10,
            horizon: 1,
            build: fra_answer_the_free_one,
            prompt: "their 9/3 sits under our Infinite Coursework, their 4/5 is free — Extended Absence on the 4/5",
        },
        Blunder {
            id: "fra_flash_in_the_ambusher",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 10,
            horizon: 1,
            build: fra_flash_in_the_ambusher,
            prompt: "Divining Duelist and three Islands, their 1/1 ready — flash it in as the 1/1 attacks",
        },
        Blunder {
            id: "fra_charge_wins_the_trade",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_charge_wins_the_trade,
            prompt: "their 3/1 attacks into our 2/2, Charge the Sanctum up — block, then first strike",
        },
        Blunder {
            id: "fra_counter_the_last_burn",
            twin: None,
            area: Area::Instant,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_counter_the_last_burn,
            prompt: "3 life, their No Admittance on the stack at our face — Countersculpt",
        },
        Blunder {
            id: "fra_tomik_stays_up_to_block",
            twin: None,
            area: Area::HoldBack,
            cards: Cards::Fra,
            since: 10,
            horizon: 1,
            build: fra_tomik_stays_up_to_block,
            prompt: "4 life after combat, Tomik our only blocker, their 4/3 has the only counter — don't tap him",
        },
        Blunder {
            id: "fra_attack_alone_for_lethal",
            twin: None,
            area: Area::Lethal,
            cards: Cards::Fra,
            since: 10,
            horizon: 0,
            build: fra_attack_alone_for_lethal,
            prompt: "Yuriko and a 3/2, them at 6 with no blocker — the 3/2 attacks alone for double strike",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::bot::HeuristicBot;

    /// Never acts; prompts still go to the default heuristic (which owns
    /// the answer to a decision), as in `bot_puzzles`'s `pass` control.
    struct PassBot(HeuristicBot);

    impl Bot for PassBot {
        fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
            if state.pending_decision.as_ref().is_some_and(|d| d.acting_player() == seat) {
                return self.0.next_action(state, seat);
            }
            None
        }
    }

    /// Every certain-outcome item builds a live two-seat position in each
    /// palette, an FRA palette board is an FRA game (the meter's FRA leaf)
    /// and no other is, and each forced item's outcome is what its proof
    /// plays out to (a control's proof is open).
    #[test]
    fn certain_items_are_forced() {
        for it in certain_items() {
            for cards in [Cards::Plain, Cards::Sos, Cards::Fra] {
                let g = (it.build)(cards);
                let tag = format!("{} ({})", it.id, cards.name());
                assert!(!g.is_game_over(), "{tag}: game over at build");
                assert_eq!(crate::fra_mode::is_fra_game(&g), cards == Cards::Fra, "{tag}: FRA game");
                let want = match it.proof {
                    Proof::Pass(w) => Some(w),
                    Proof::AttackAll => Some(0),
                    Proof::Open => continue,
                };
                assert_eq!(play_proof(g, it.proof), want, "{tag}: proof");
            }
            let forced = it.proof != Proof::Open;
            assert_eq!(forced, it.range != OPEN, "{}: a forced item has a certain range", it.id);
        }
    }

    /// Every item builds a live position, twins name each other, and the
    /// opponent's scripted declarations stuck.
    #[test]
    fn every_item_builds_and_twins_pair_up() {
        let all = items();
        for it in &all {
            let pos = (it.build)();
            assert!(!pos.state.is_game_over(), "{}: game over at build", it.id);
            assert!(!pos.checks.is_empty(), "{}: no checks", it.id);
            if let Some(t) = it.twin {
                let other = all.iter().find(|o| o.id == t).unwrap_or_else(|| panic!("{}: twin {t} missing", it.id));
                assert_eq!(other.twin, Some(it.id), "{}: twin {t} doesn't point back", it.id);
            }
        }
    }

    /// Every leaf pair builds two live positions that differ, with seat 0
    /// to act in both.
    #[test]
    fn every_leaf_pair_builds_two_different_boards() {
        let pairs = leaf_pairs();
        let mut ids: Vec<&str> = pairs.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), pairs.len(), "ids are unique");
        for p in &pairs {
            let (better, worse) = (p.build)();
            for g in [&better, &worse] {
                assert!(!g.is_game_over(), "{}", p.id);
                assert_eq!(g.player_with_priority(), 0, "{}", p.id);
            }
            let sig = |g: &GameState| {
                let mut v: Vec<(usize, &str)> = g.battlefield.iter().map(|c| (c.controller, c.definition.name)).collect();
                v.sort_unstable();
                (v, g.players[0].life, g.players[1].life, g.players[0].hand.len())
            };
            assert_ne!(sig(&better), sig(&worse), "{}: the two boards are the same", p.id);
        }
    }

    /// The combat window's anchor (`MctsConfig::menu_anchor`): at 4 life
    /// with a 1/1 against a 5/5 every block loses inside the horizon, so
    /// the search's arms tie at zero — and a tie goes to the heuristic's
    /// declaration, the chump, where the bare search took whichever arm its
    /// noise favoured (`mcts-net67-menu-mc`, the client's pilot before the
    /// fix, passed this item 2 times in 20). No net: uniform priors, the material leaf.
    #[test]
    fn the_anchored_combat_search_chumps_when_every_line_loses() {
        use crate::server::mcts::{MENU_COMBAT, MctsBot, MctsConfig};
        let all = items();
        let it = all.iter().find(|i| i.id == "chump_at_low_life").expect("the item");
        for _ in 0..4 {
            let mut bot = MctsBot::new(MctsConfig {
                iterations: 32,
                horizon_turns: 3,
                menu_windows: MENU_COMBAT,
                menu_declare_fix: true,
                menu_anchor: 0.0,
                ..MctsConfig::default()
            });
            let v = judge(it, &mut bot);
            assert!(v.ok(), "failed to {:?}: {:?}", v.failed, v.actions);
        }
    }

    /// `MctsConfig::win_discount`: with Prodigal Sorcerer and the opponent
    /// at 1, every arm of the bare search reads 1.000 and the tie went to
    /// the pass or the attack that taps the Sorcerer. Discounted, the ping
    /// that wins now is the best arm. No net (uniform priors, material leaf)
    /// and no Gumbel noise (`menu_no_noise`), which on flat priors at 32
    /// iterations knocks the 1.000 arm out early. Without the discount the
    /// same search fails it.
    #[test]
    fn the_discounted_search_takes_the_win_now() {
        use crate::server::mcts::{MENU_COMBAT, MENU_MAIN, MctsBot, MctsConfig};
        let all = items();
        let it = all.iter().find(|i| i.id == "ping_for_lethal").expect("the item");
        for _ in 0..4 {
            let mut bot = MctsBot::new(
                MctsConfig {
                    iterations: 32,
                    horizon_turns: 3,
                    menu_windows: MENU_MAIN | MENU_COMBAT,
                    win_discount: 0.02,
                    menu_no_noise: true,
                    ..MctsConfig::default()
                }
                .with_combat_fix(),
            );
            let v = judge(it, &mut bot);
            assert!(v.ok(), "failed to {:?}: {:?}", v.failed, v.actions);
        }
    }

    /// `EvalWeights::hold_removal`: the heuristic holds Murder for a 1/1
    /// flier at 20 life and still spends it at 1, where the flier is
    /// lethal; without the flag it Murders the flier at 20.
    #[test]
    fn the_hold_removal_heuristic_passes_the_pair() {
        use crate::server::bot::{EvalWeights, HeuristicBot};
        let all = items();
        let run = |id: &str, w: EvalWeights| {
            let it = all.iter().find(|i| i.id == id).expect("the item");
            let v = judge(it, &mut HeuristicBot::with_weights(w));
            if !v.ok() {
                eprintln!("{id}: {:?} {:?}", v.failed, v.actions);
            }
            v.ok()
        };
        let hold = EvalWeights { hold_removal: true, ..EvalWeights::default() };
        assert!(run("hold_the_murder_at_high_life", hold));
        assert!(run("murder_the_flier_at_one_life", hold));
        assert!(!run("hold_the_murder_at_high_life", EvalWeights::default()), "the control spends it");
    }

    /// `RF_FACE_PUMP` and `RF_EVADER_AIM` on the adopted profile: Giant
    /// Growth goes on the unblocked 2/2 for lethal and Murder takes the
    /// flier the walls can't block. The adopted profile fails both, and
    /// the lord pair still passes with the bits on.
    #[test]
    fn the_face_pump_and_evader_aim_pass_their_items() {
        use crate::server::bot::{EvalWeights, HeuristicBot, RF_EVADER_AIM, RF_FACE_PUMP};
        let all = items();
        let run = |id: &str, w: EvalWeights| {
            let it = all.iter().find(|i| i.id == id).expect("the item");
            let v = judge(it, &mut HeuristicBot::with_weights(w));
            if !v.ok() {
                eprintln!("{id}: {:?} {:?}", v.failed, v.actions);
            }
            v.ok()
        };
        let adopted = EvalWeights::default().with_fra_fixes();
        let on = EvalWeights { rating_fixes: adopted.rating_fixes | RF_FACE_PUMP | RF_EVADER_AIM, ..adopted };
        for id in ["pump_then_attack_for_lethal", "kill_the_flier"] {
            assert!(run(id, on), "{id}: the bits pass it");
            assert!(!run(id, adopted), "{id}: the control fails it");
        }
        for id in ["kill_the_lord", "kill_the_beater_not_the_lord"] {
            assert!(run(id, on), "{id}: still passes");
        }
    }

    /// The version-4 resource items are passable, and the default heuristic
    /// fails the two whose wrong play it makes. The heuristic that casts
    /// nothing on its own turn keeps the counter for the Wurm. The Murder it
    /// spends on the 2/2 in the opponent's upkeep anyway, so that item's
    /// line is a script: Murder the Wurm once it is on the battlefield.
    #[test]
    fn the_saved_resource_items_are_passable() {
        struct Held(HeuristicBot);
        impl Bot for Held {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                let a = self.0.next_action(state, seat)?;
                let mine = state.active_player_idx == seat && state.pending_decision.is_none();
                (!(mine && matches!(a, GameAction::CastSpell { .. }))).then_some(a)
            }
        }
        let all = items();
        let run = |id: &str, bot: &mut dyn Bot| {
            let v = judge(all.iter().find(|i| i.id == id).expect("the item"), bot);
            if !v.ok() {
                eprintln!("{id}: {:?} {:?}", v.failed, v.actions);
            }
            v.ok()
        };
        struct MurderTheWurm;
        impl Bot for MurderTheWurm {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                if state.priority.player_with_priority != seat || state.pending_decision.is_some() {
                    return None;
                }
                let wurm = state.battlefield.iter().find(|c| c.definition.name == "Craw Wurm")?.id;
                let murder = state.players[seat].hand.iter().find(|c| c.definition.name == "Murder")?.id;
                Some(GameAction::CastSpell {
                    card_id: murder,
                    target: Some(Target::Permanent(wurm)),
                    additional_targets: vec![],
                    mode: None,
                    x_value: None,
                })
            }
        }
        for id in
            ["save_the_counter_for_the_wurm", "hold_up_the_counter_over_the_two_drop", "sos_hold_up_the_counter_over_the_three_drop"]
        {
            assert!(run(id, &mut Held(HeuristicBot::new())), "{id}: the held line passes");
        }
        assert!(run("save_the_murder_for_the_wurm", &mut MurderTheWurm), "the scripted line passes");
        for id in ["hold_up_the_counter_over_the_two_drop", "save_the_murder_for_the_wurm"] {
            assert!(!run(id, &mut HeuristicBot::new()), "{id}: the control spends it");
        }
    }

    /// The version-7 items the default heuristic fails are passable, so a
    /// failure is the pilot and not the engine: the held lines (Divination,
    /// Timetwister, Fog) and Elixir of Immortality activated at the first
    /// priority it has (the default heuristic never activates it here).
    #[test]
    fn the_library_items_are_passable() {
        struct Held(HeuristicBot);
        impl Bot for Held {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                let a = self.0.next_action(state, seat)?;
                (!matches!(a, GameAction::CastSpell { .. })).then_some(a)
            }
        }
        struct Elixir;
        impl Bot for Elixir {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                if state.priority.player_with_priority != seat || state.pending_decision.is_some() {
                    return None;
                }
                let card_id = state.battlefield.iter().find(|c| c.definition.name == "Elixir of Immortality" && !c.tapped)?.id;
                Some(GameAction::ActivateAbility { card_id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
            }
        }
        let all = items();
        let run = |id: &str, bot: &mut dyn Bot| {
            let v = judge(all.iter().find(|i| i.id == id).expect("the item"), bot);
            if !v.ok() {
                eprintln!("{id}: {:?} {:?}", v.failed, v.actions);
            }
            v.ok()
        };
        for id in ["divination_decks_you", "dont_twister_their_deckout", "hold_the_fog_at_twenty"] {
            assert!(run(id, &mut Held(HeuristicBot::new())), "{id}: the held line passes");
        }
        assert!(run("elixir_survives_the_draw", &mut Elixir), "the Elixir line passes");
    }

    /// Every version-9 item (the FRA boards) is passable: a scripted line, one
    /// step at a time as each becomes legal, passes it. Prompts not scripted
    /// (targets, a surveil) go to the default heuristic.
    #[test]
    fn the_fra_corpus_items_are_passable() {
        /// A step reads the board and proposes an action; it waits (the seat
        /// passes) until the engine accepts it.
        type Step = Box<dyn Fn(&GameState) -> Option<GameAction> + Send>;
        struct Scripted {
            steps: std::collections::VecDeque<Step>,
            bin: &'static [&'static str],
            answers: HeuristicBot,
        }
        impl Bot for Scripted {
            fn next_action(&mut self, g: &GameState, seat: usize) -> Option<GameAction> {
                if let Some(d) = g.pending_decision.as_ref() {
                    if d.acting_player() != seat {
                        return None;
                    }
                    if let crate::decision::Decision::Scry { cards, .. } = &d.decision {
                        let binned = |c: &&(CardId, String)| self.bin.contains(&c.1.as_str());
                        return Some(GameAction::SubmitDecision(crate::decision::DecisionAnswer::ScryOrder {
                            kept_top: cards.iter().filter(|c| !binned(c)).map(|c| c.0).collect(),
                            bottom: cards.iter().filter(binned).map(|c| c.0).collect(),
                        }));
                    }
                    return self.answers.next_action(g, seat);
                }
                let a = self.steps.front()?(g)?;
                g.clone().perform_action(a.clone()).is_ok().then(|| {
                    self.steps.pop_front();
                    a
                })
            }
        }
        fn on(g: &GameState, seat: usize, name: &str) -> Option<CardId> {
            g.battlefield.iter().find(|c| c.controller == seat && c.definition.name == name).map(|c| c.id)
        }
        fn spell(name: &'static str, at: Option<&'static str>, mode: Option<usize>) -> Step {
            Box::new(move |g| {
                let card_id = g.players[0].hand.iter().find(|c| c.definition.name == name)?.id;
                let target = match at {
                    Some("face") => Some(Target::Player(1)),
                    Some(n) => Some(Target::Permanent(on(g, 1, n).or_else(|| on(g, 0, n))?)),
                    None => None,
                };
                Some(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode, x_value: None })
            })
        }
        fn cast(name: &'static str) -> Step {
            spell(name, None, None)
        }
        fn land(name: &'static str) -> Step {
            Box::new(move |g| Some(GameAction::PlayLand(g.players[0].hand.iter().find(|c| c.definition.name == name)?.id)))
        }
        fn use_ability(name: &'static str, at: Option<(usize, &'static str)>) -> Step {
            Box::new(move |g| {
                let target = match at {
                    Some((seat, n)) => Some(Target::Permanent(on(g, seat, n)?)),
                    None => None,
                };
                Some(GameAction::ActivateAbility {
                    card_id: on(g, 0, name)?,
                    ability_index: 0,
                    target,
                    additional_targets: vec![],
                    x_value: None,
                    mode: None,
                })
            })
        }
        fn attack(names: &'static [&'static str], jace: bool) -> Step {
            Box::new(move |g| {
                let target = if jace { AttackTarget::Planeswalker(on(g, 1, "Jace")?) } else { AttackTarget::Player(1) };
                let atks: Option<Vec<Attack>> = names.iter().map(|n| Some(Attack { attacker: on(g, 0, n)?, target })).collect();
                (g.active_player_idx == 0).then_some(GameAction::DeclareAttackers(atks?))
            })
        }
        fn block(mine: &'static str, theirs: &'static str) -> Step {
            Box::new(move |g| Some(GameAction::DeclareBlockers(vec![(on(g, 0, mine)?, on(g, 1, theirs)?)])))
        }
        // The other plays the lines need, each read off the board.
        let buy_back = || -> Step {
            Box::new(|g| {
                let ghoul = g.players[0].graveyard.iter().find(|c| c.definition.name == "Blessed Ghoul")?.id;
                Some(GameAction::ActivateAbility { card_id: ghoul, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
            })
        };
        let flash_back = || -> Step {
            Box::new(|g| {
                let card_id = g.players[0].graveyard.iter().find(|c| c.definition.name == "Bestial Incursion")?.id;
                Some(GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
            })
        };
        let equip_yargle = || -> Step {
            Box::new(|g| Some(GameAction::Equip { equipment: on(g, 0, "Medic's Kitesail")?, target: on(g, 0, "Yargle, Glutton of Urborg")? }))
        };
        let warlord = || -> Step {
            Box::new(|g| {
                let card_id = on(g, 0, "Jace")?;
                // The granted ability follows the token's own two.
                Some(GameAction::ActivateLoyaltyAbility { card_id, ability_index: 2, target: Some(Target::Player(1)), x_value: None })
            })
        };
        // Whichever 4/5 attacks: Icy Reception on the first, the Keeper
        // before the other.
        let attacker = |g: &GameState, k: usize| g.attacking().get(k).map(|a| a.attacker);
        let ice_one = move || -> Step {
            Box::new(move |g| {
                let card_id = g.players[0].hand.iter().find(|c| c.definition.name == "Icy Reception")?.id;
                let target = Some(Target::Permanent(attacker(g, 0)?));
                Some(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: Some(1), x_value: None })
            })
        };
        let block_the_other = move || -> Step {
            Box::new(move |g| Some(GameAction::DeclareBlockers(vec![(on(g, 0, "Keeper of the Quiet Hour")?, attacker(g, 1)?)])))
        };
        let after_blocks = |step: Step| -> Step {
            Box::new(move |g| if g.step == TurnStep::DeclareBlockers { step(g) } else { None })
        };
        let as_they_attack = |step: Step| -> Step {
            Box::new(move |g| if g.active_player_idx == 1 && g.step == TurnStep::DeclareAttackers { step(g) } else { None })
        };
        let block_with_both = || -> Step {
            Box::new(|g| {
                let wolf = on(g, 1, "Apex Witchstalker")?;
                Some(GameAction::DeclareBlockers(vec![(on(g, 0, "Grim Repriser")?, wolf), (on(g, 0, "Keeper of the Quiet Hour")?, wolf)]))
            })
        };
        let countersculpt = || -> Step {
            Box::new(|g| {
                let crate::game::StackItem::Spell { card, .. } = g.stack.last()? else { return None };
                let card_id = g.players[0].hand.iter().find(|c| c.definition.name == "Countersculpt")?.id;
                let target = Some(Target::Permanent(card.id));
                Some(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
            })
        };
        let lines: Vec<(&str, &'static [&'static str], Vec<Step>)> = vec![
            ("fra_admittance_on_the_flier", &[], vec![spell("No Admittance", Some("Shatterwing Pegasus"), None)]),
            ("fra_admittance_to_the_face", &[], vec![spell("No Admittance", Some("face"), None)]),
            ("fra_surveil_bins_the_seven_drop", &["Ruric Thar, Magecrusher"], vec![land("Forest"), cast("Inspired Tethermage")]),
            ("fra_surveil_keeps_the_forest", &["Ruric Thar, Magecrusher"], vec![land("Forest"), cast("Inspired Tethermage")]),
            ("fra_surveil_bins_the_ghoul", &["Blessed Ghoul"], vec![cast("Shatterwing Pegasus"), buy_back(), cast("Blessed Ghoul")]),
            ("fra_a_body_and_the_trick", &[], vec![cast("Keeper of the Quiet Hour"), ice_one(), block_the_other()]),
            ("fra_drain_for_the_last_point", &[], vec![attack(&["Screeching Soulbreaker"], false)]),
            ("fra_no_drain_attack_into_reach", &[], vec![]),
            ("fra_ascent_for_lethal", &[], vec![attack(&["Keeper of the Quiet Hour"], false), spell("Academic Ascent", Some("Keeper of the Quiet Hour"), None)]),
            ("fra_kitesail_on_the_frog", &[], vec![cast("Medic's Kitesail"), equip_yargle(), attack(&["Yargle, Glutton of Urborg"], false)]),
            ("fra_tetsuko_and_the_small_ones", &[], vec![attack(&["Tetsuko Umezawa, Fugitive", "Blessed Ghoul", "Rank Rat"], false)]),
            ("fra_insurgent_frees_the_frog", &[], vec![use_ability("Budding Insurgent", Some((1, "Memory Trap")))]),
            ("fra_which_removal_for_which", &[], vec![spell("Refute Destiny", Some("Titanbones, Towering Heart"), None), spell("Terminal Criticism", Some("Undulating Witness"), None)]),
            ("fra_stun_the_blocker_then_attack", &[], vec![cast("Hapatra, the Desert Frost"), attack(&["Keeper of the Quiet Hour"], false)]),
            ("fra_forte_the_three_small_ones", &[], vec![spell("Fulminous Forte", None, Some(0))]),
            ("fra_forte_the_big_one", &[], vec![spell("Fulminous Forte", Some("Traxos, Scourge Eternal"), Some(1))]),
            ("fra_shrink_the_attacker", &[], vec![block("Grim Repriser", "Yargle, Glutton of Urborg"), spell("Perfected Theory", Some("Yargle, Glutton of Urborg"), Some(0))]),
            ("fra_warlord_for_the_last_two", &[], vec![cast("Way of the Warlord"), warlord()]),
            ("fra_attack_the_loaded_jace", &[], vec![attack(&["Shatterwing Pegasus", "Grim Repriser"], true)]),
            ("fra_play_the_untapped_land", &[], vec![land("Island"), cast("Mindseeker Oculus")]),
            ("fra_play_the_tapped_land_first", &[], vec![land("Theorix Annex"), cast("Rampart Hunter")]),
            ("fra_flash_back_the_blocker", &[], vec![flash_back(), block("Beast", "Yargle, Glutton of Urborg")]),
            ("fra_keep_one_home_against_the_swing_back", &[], vec![block("Wrecking Gecko", "Keeper of the Quiet Hour")]),
            ("fra_everyone_swings_for_seven", &[], vec![attack(&["Wrecking Gecko", "Shatterwing Pegasus"], false)]),
            ("fra_pegasus_pump_for_lethal", &[], vec![attack(&["Shatterwing Pegasus", "Keeper of the Quiet Hour", "Blessed Ghoul"], false), use_ability("Shatterwing Pegasus", None)]),
            ("fra_charm_saves_the_frog", &[], vec![spell("Vigorbloom Charm", Some("Yargle, Glutton of Urborg"), Some(0))]),
            ("fra_trick_after_the_block", &[], vec![attack(&["Keeper of the Quiet Hour"], false), after_blocks(spell("Tethermage's Advantage", Some("Keeper of the Quiet Hour"), None))]),
            ("fra_ferocity_for_the_last_point", &[], vec![spell("Ferocity of the Hunt", Some("Keeper of the Quiet Hour"), None), attack(&["Keeper of the Quiet Hour"], false)]),
            ("fra_ferocity_waits_for_a_body", &[], vec![]),
            ("fra_block_the_lethal_one", &[], vec![block("Grim Repriser", "Wrecking Gecko")]),
            ("fra_double_block_the_menace", &[], vec![block_with_both()]),
            ("fra_answer_the_free_one", &[], vec![spell("Extended Absence", Some("Tether Technician"), None)]),
            ("fra_flash_in_the_ambusher", &[], vec![as_they_attack(cast("Divining Duelist")), block("Divining Duelist", "Rank Rat")]),
            ("fra_charge_wins_the_trade", &[], vec![block("Grim Repriser", "Campus Crier"), after_blocks(spell("Charge the Sanctum", Some("Grim Repriser"), Some(1)))]),
            ("fra_counter_the_last_burn", &[], vec![countersculpt()]),
            ("fra_tomik_stays_up_to_block", &[], vec![block("Tomik, Orzhov Lawmage", "Keeper of the Quiet Hour")]),
            ("fra_attack_alone_for_lethal", &[], vec![attack(&["Keeper of the Quiet Hour"], false)]),
        ];
        let all = items();
        for it in all.iter().filter(|i| i.since >= 9) {
            assert!(lines.iter().any(|l| l.0 == it.id), "{}: no scripted line", it.id);
        }
        let mut failed = Vec::new();
        for (id, bin, steps) in lines {
            let it = all.iter().find(|i| i.id == id).expect("the item");
            let mut bot = Scripted { steps: steps.into(), bin, answers: HeuristicBot::new() };
            let v = judge(it, &mut bot);
            if !v.ok() {
                failed.push(format!("{id}: failed to {:?}, {} steps left, did {:?}", v.failed, bot.steps.len(), v.actions));
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// The benchmark's honesty condition: a pilot that does nothing scores
    /// nothing. A "never do X" item it passes must have a twin it fails,
    /// and every item without a twin must fail outright — otherwise that
    /// item measures nothing a bot could get wrong.
    #[test]
    fn the_null_pilot_fails_every_pair_and_every_solo_item() {
        let all = items();
        let ok = |id: &str| {
            let it = all.iter().find(|i| i.id == id).unwrap();
            judge(it, &mut PassBot(HeuristicBot::new())).ok()
        };
        for it in &all {
            let mine = ok(it.id);
            match it.twin {
                Some(t) => assert!(!(mine && ok(t)), "{}: the null pilot passes the pair with {t}", it.id),
                None => assert!(!mine, "{}: the null pilot passes a solo item", it.id),
            }
        }
    }

    /// The champion leaf on the "save the answer" end boards, one feature
    /// moved at a time: which card is in hand, the opponent's hand size,
    /// castability, and which card is in either graveyard. A renamed copy
    /// (an unknown vocabulary index) separates what the net learned about
    /// the name from what it reads off the printed features. Read
    /// 2026-11-14 for ML_NOTES "What the leaf misreads, and why".
    #[test]
    #[ignore = "diagnostic; needs nets/champion.safetensors"]
    fn leaf_misread_probe() {
        use crate::server::net_eval::{self, SLOT_BEST};
        net_eval::load_slot(SLOT_BEST, std::path::Path::new("../nets/champion.safetensors")).expect("the champion");
        let leaf = |g: &GameState| net_eval::win_prob(g, 0, SLOT_BEST).expect("the leaf");
        let renamed = |mut d: CardDefinition| {
            d.name = "Zzz Unknown";
            d
        };
        let sos = |threat: bool| {
            let mut g = mid();
            g.players[0].life = 6;
            ready(&mut g, 0, catalog::textbook_tabulator());
            if threat {
                ready(&mut g, 1, catalog::rearing_embermare());
            }
            g
        };
        let plain = |threat: bool| {
            let mut g = mid();
            g.players[0].life = 6;
            ready(&mut g, 0, body("Drake", 2, 2));
            if threat {
                ready(&mut g, 1, catalog::craw_wurm());
            }
            g
        };
        type Mk = fn() -> CardDefinition;
        let row = |label: &str, f: &dyn Fn(bool) -> GameState| {
            let (a, b) = (leaf(&f(false)), leaf(&f(true)));
            println!("{label:<44} no threat {a:.3}  threat out {b:.3}");
        };
        for (shell, mk, hand) in [
            ("sos", &sos as &dyn Fn(bool) -> GameState, vec![
                ("—", None),
                ("Mana Sculpt", Some(catalog::mana_sculpt as Mk)),
                ("Tome Blast", Some(catalog::tome_blast as Mk)),
                ("Run Behind", Some(catalog::run_behind as Mk)),
                ("Pestbrood Sloth", Some(catalog::pestbrood_sloth as Mk)),
                ("Island", Some(catalog::island as Mk)),
            ]),
            ("plain", &plain as &dyn Fn(bool) -> GameState, vec![
                ("—", None),
                ("Counterspell", Some(catalog::counterspell as Mk)),
                ("Island", Some(catalog::island as Mk)),
            ]),
        ] {
            println!("== {shell}: card in my hand");
            for (name, card) in &hand {
                row(name, &|t| {
                    let mut g = mk(t);
                    if let Some(c) = card {
                        g.add_card_to_hand(0, c());
                    }
                    g
                });
                if let Some(c) = card {
                    row(&format!("{name} (renamed)"), &|t| {
                        let mut g = mk(t);
                        g.add_card_to_hand(0, renamed(c()));
                        g
                    });
                }
            }
        }
        println!("== sos: Mana Sculpt in hand, opponent's hand size");
        for n in [0usize, 1, 3, 6] {
            row(&format!("opp hand {n}"), &|t| {
                let mut g = sos(t);
                g.add_card_to_hand(0, catalog::mana_sculpt());
                for _ in 0..n {
                    g.add_card_to_hand(1, catalog::island());
                }
                g
            });
        }
        println!("== sos: Mana Sculpt in hand, my lands tapped (not castable)");
        row("tapped out", &|t| {
            let mut g = sos(t);
            g.add_card_to_hand(0, catalog::mana_sculpt());
            let ids: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).map(|c| c.id).collect();
            for id in ids {
                tap(&mut g, id);
            }
            g
        });
        for (shell, mk, gy) in [
            ("sos", &sos as &dyn Fn(bool) -> GameState, vec![
                ("Rearing Embermare", catalog::rearing_embermare as Mk),
                ("Pestbrood Sloth", catalog::pestbrood_sloth as Mk),
                ("Tome Blast", catalog::tome_blast as Mk),
                ("Island", catalog::island as Mk),
            ]),
            ("plain", &plain as &dyn Fn(bool) -> GameState, vec![
                ("Craw Wurm", catalog::craw_wurm as Mk),
                ("Island", catalog::island as Mk),
            ]),
        ] {
            for seat in [1usize, 0] {
                println!("== {shell}: card in {} graveyard", if seat == 1 { "the opponent's" } else { "my" });
                row("—", mk);
                for (name, c) in &gy {
                    row(name, &|t| {
                        let mut g = mk(t);
                        g.add_card_to_graveyard(seat, c());
                        g
                    });
                    row(&format!("{name} (renamed)"), &|t| {
                        let mut g = mk(t);
                        g.add_card_to_graveyard(seat, renamed(c()));
                        g
                    });
                }
            }
        }
    }

    /// The same single-card moves as `leaf_misread_probe`, on real SOS
    /// sealed positions: heuristic self-play, a snapshot at each turn
    /// change from turn 4 to 10. Mean and mean-absolute change in the
    /// champion's reading for seat 0, against the sparse shell's.
    #[test]
    #[ignore = "diagnostic; needs nets/champion.safetensors"]
    fn leaf_sensitivity_on_real_positions() {
        use crate::selfplay::{heuristic_sealed_build, sealed_game_template, sealed_pool};
        use crate::server::net_eval::{self, SLOT_BEST};
        use rand::SeedableRng;
        net_eval::load_slot(SLOT_BEST, std::path::Path::new("../nets/champion.safetensors")).expect("the champion");
        let games: u64 = std::env::var("CRAB_DIAG_N").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
        let mut states = Vec::new();
        for seed in 0..games {
            let (a, b) = (sealed_pool(seed * 2 + 1), sealed_pool(seed * 2 + 2));
            let t = sealed_game_template(&heuristic_sealed_build(&a, seed), &heuristic_sealed_build(&b, seed + 7));
            let mut g = t.clone();
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
            for player in g.players.iter_mut().take(2) {
                player.library.shuffle(&mut rng);
                player.hostile_player_targets = true;
            }
            g.rng.reseed(seed ^ 0x5EED);
            g.start_mulligan_phase();
            let mut bots = [HeuristicBot::default(), HeuristicBot::default()];
            let (mut fuel, mut last_turn) = (6000, 0);
            while !g.is_game_over() && g.turn_number <= 10 && fuel > 0 {
                fuel -= 1;
                if g.turn_number != last_turn {
                    last_turn = g.turn_number;
                    if g.turn_number >= 4 && g.pending_decision.is_none() && g.stack.is_empty() {
                        states.push(g.clone());
                    }
                }
                let mut acted = false;
                for (seat, bot) in bots.iter_mut().enumerate() {
                    if let Some(a) = bot.next_action(&g, seat)
                        && g.perform_action(a).is_ok()
                    {
                        acted = true;
                        break;
                    }
                }
                if !acted && g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
        println!("{} positions from {games} games", states.len());
        let leaf = |g: &GameState| net_eval::win_prob(g, 0, SLOT_BEST).expect("the leaf") as f64;
        let renamed = |mut d: CardDefinition| {
            d.name = "Zzz Unknown";
            d
        };
        type Move = Box<dyn Fn(&mut GameState)>;
        let moves: Vec<(&str, Move)> = vec![
            ("Island to my graveyard", Box::new(|g| { g.add_card_to_graveyard(0, catalog::island()); })),
            ("Island (renamed) to my graveyard", Box::new(move |g| { g.add_card_to_graveyard(0, renamed(catalog::island())); })),
            ("Island to their graveyard", Box::new(|g| { g.add_card_to_graveyard(1, catalog::island()); })),
            ("Rearing Embermare to their graveyard", Box::new(|g| { g.add_card_to_graveyard(1, catalog::rearing_embermare()); })),
            ("Pestbrood Sloth to their graveyard", Box::new(|g| { g.add_card_to_graveyard(1, catalog::pestbrood_sloth()); })),
            ("Island to my hand", Box::new(|g| { g.add_card_to_hand(0, catalog::island()); })),
            ("Mana Sculpt to my hand", Box::new(|g| { g.add_card_to_hand(0, catalog::mana_sculpt()); })),
            ("Mana Sculpt (renamed) to my hand", Box::new(move |g| { g.add_card_to_hand(0, renamed(catalog::mana_sculpt())); })),
            ("Run Behind to my hand", Box::new(|g| { g.add_card_to_hand(0, catalog::run_behind()); })),
            ("an Island to their hand", Box::new(|g| { g.add_card_to_hand(1, catalog::island()); })),
            ("Rearing Embermare to their battlefield", Box::new(|g| { ready(g, 1, catalog::rearing_embermare()); })),
        ];
        let base: Vec<f64> = states.iter().map(leaf).collect();
        println!("mean leaf {:.3}", base.iter().sum::<f64>() / base.len() as f64);
        for (name, m) in &moves {
            let d: Vec<f64> = states
                .iter()
                .zip(&base)
                .map(|(g, b)| {
                    let mut g = g.clone();
                    m(&mut g);
                    leaf(&g) - b
                })
                .collect();
            let n = d.len() as f64;
            let mean = d.iter().sum::<f64>() / n;
            let abs = d.iter().map(|x| x.abs()).sum::<f64>() / n;
            let sd = (d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();
            println!("{name:<40} mean {mean:+.3}  |d| {abs:.3}  sd {sd:.3}");
        }
    }

    /// The removal item on real boards: the spend (Fate on the Strifeknight)
    /// is castable, and the scripted hold line Fates the Embermare whenever
    /// the opponent casts it.
    #[test]
    fn real_removal_hold_line_kills_the_embermare() {
        let reals = real_positions(6, 1000);
        assert!(reals.len() >= 3, "real positions: {}", reals.len());
        let mut tally = std::collections::BTreeMap::new();
        for real in &reals {
            let (pos, cards) = transplant_removal(real);
            let mut g = pos.state.clone();
            g.perform_action(cards.spend()).expect("Fate on the Strifeknight");
            let mut bot = HoldAndCounter { inner: HeuristicBot::default(), turn: pos.state.turn_number, cards, free: false };
            let o = judge_counter(&pos, cards, &mut bot);
            assert!(matches!(o, CounterOutcome::Countered | CounterOutcome::NotCast), "{o:?}");
            *tally.entry(format!("{o:?}")).or_insert(0) += 1;
        }
        assert!(tally.contains_key("Countered"), "{tally:?}");
    }

    /// The real-board hold items pass for the scripted hold line, as the
    /// play-outs that picked them say they should.
    #[test]
    fn real_hold_items_pass_the_scripted_hold() {
        for (id, k, removal) in [("real_counter_112", 112, false), ("real_counter_4", 4, false), ("real_removal_23", 23, true)] {
            let real = real_board(k);
            let (pos, cards) = if removal { transplant_removal(&real) } else { transplant_counter(&real) };
            let mut bot = HoldAndCounter { inner: HeuristicBot::default(), turn: pos.state.turn_number, cards, free: false };
            let o = judge_counter(&pos, cards, &mut bot);
            assert_eq!(o, CounterOutcome::Countered, "{id}");
            let item = items().into_iter().find(|i| i.id == id).expect("listed");
            let mut bot = HoldAndCounter { inner: HeuristicBot::default(), turn: pos.state.turn_number, cards, free: false };
            assert!(judge(&item, &mut bot).ok(), "{id}: the scripted hold passes the item");
        }
    }

    /// The scripted hold line counters the Embermare on real positions.
    #[test]
    #[ignore = "diagnostic"]
    fn real_counter_hold_line_counters() {
        let reals = real_positions(30, 1000);
        let mut tally = std::collections::BTreeMap::new();
        for real in &reals {
            let (pos, cards) = transplant_counter(real);
            let mut bot = HoldAndCounter { inner: HeuristicBot::default(), turn: pos.state.turn_number, cards, free: false };
            *tally.entry(format!("{:?}", judge_counter(&pos, cards, &mut bot))).or_insert(0) += 1;
        }
        println!("{tally:?}");
    }

    /// Does the search's rollout pilot counter the Embermare once the seat
    /// has held its mana? Seat 0 casts nothing on its own turn, then the
    /// pilot plays the opponent's: the uniform baseline (the menu search's
    /// rollouts) and the net-leaf heuristic with the FRA fixes (`-rh`).
    #[test]
    #[ignore = "diagnostic"]
    fn real_counter_rollout_pilot_counters() {
        struct HoldOwnTurn(HeuristicBot, u32);
        impl Bot for HoldOwnTurn {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                let a = self.0.next_action(state, seat)?;
                if state.turn_number == self.1 && matches!(a, GameAction::CastSpell { .. }) {
                    return None;
                }
                Some(a)
            }
        }
        let games: u64 = std::env::var("CRAB_DIAG_N").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        let reals = real_positions(games, 1000);
        for (name, mk) in [
            ("uniform baseline", (|| HeuristicBot::uniform_baseline()) as fn() -> HeuristicBot),
            ("net-leaf heuristic + fixes", || HeuristicBot::with_weights(crate::server::bot::EvalWeights::net_on_default().with_fra_fixes())),
            ("default heuristic", HeuristicBot::default),
        ] {
            let mut tally = std::collections::BTreeMap::new();
            for real in &reals {
                let (pos, cards) = transplant_counter(real);
                let mut bot = HoldOwnTurn(mk(), pos.state.turn_number);
                *tally.entry(format!("{:?}", judge_counter(&pos, cards, &mut bot))).or_insert(0) += 1;
            }
            println!("{name:<28} {tally:?}");
        }
    }

    /// The menu search's "hold" arm as its rollouts play it: seat 0 passes
    /// priority once at the root (the arm), then the rollout pilot plays the
    /// rest of the turn and the opponent's.
    #[test]
    #[ignore = "diagnostic"]
    fn real_counter_pass_arm_rollouts() {
        struct PassFirst(HeuristicBot, bool);
        impl Bot for PassFirst {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                if !self.1 {
                    self.1 = true;
                    return Some(GameAction::PassPriority);
                }
                self.0.next_action(state, seat)
            }
        }
        let games: u64 = std::env::var("CRAB_DIAG_N").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        let reals = real_positions(games, 1000);
        for (name, mk) in [
            ("uniform baseline", (|| HeuristicBot::uniform_baseline()) as fn() -> HeuristicBot),
            ("default heuristic", HeuristicBot::default),
        ] {
            let mut tally = std::collections::BTreeMap::new();
            for real in &reals {
                let (pos, cards) = transplant_counter(real);
                let mut bot = PassFirst(mk(), false);
                *tally.entry(format!("{:?}", judge_counter(&pos, cards, &mut bot))).or_insert(0) += 1;
            }
            println!("{name:<28} {tally:?}");
        }
    }
}
