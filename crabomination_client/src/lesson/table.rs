//! The guided game's table: both decks in a fixed order, and the opponent
//! that plays the other one.
//!
//! The order is the lesson plan. Followed turn by turn it brings up a land, a
//! creature, an attack to block, a creature to remove, an attack of one's
//! own, a blocker that calls for a trick, and a last attack that wins:
//!
//! | Turn | You draw | The Bot plays |
//! |---|---|---|
//! | 1 | - | |
//! | 2 | | Merfolk of the Pearl Trident (1/1) |
//! | 3 | Mountain | |
//! | 4 | | attacks with it, then Coral Merfolk (2/1) |
//! | 5 | Shock | |
//! | 6 | | Horned Turtle (1/4) |
//! | 7 | Brute Strength | |
//! | 9 | Mountain | |
//!
//! Each deck is one color, so that what pays for a card is never a choice.

use std::time::Duration;

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog::*;
use crabomination::game::{Attack, AttackTarget, GameAction, GameState, TurnStep};
use crabomination::player::Player;
use crabomination::server::bot::{Bot, HeuristicBot};

/// Less than the usual 20, to keep the game short.
pub const BOT_LIFE: i32 = 10;

type Make = fn() -> CardDefinition;

/// Your cards from the top: a hand of seven, then the draws.
const YOURS: &[Make] = &[
    mountain, mountain, mountain, swab_goblin, defiant_khenra, goblin_piker, hill_giant,
    mountain, shock, brute_strength, mountain, hill_giant, shock, mountain,
];
/// And what the deck goes on with, over and over.
const YOUR_REST: &[Make] = &[goblin_piker, mountain, swab_goblin, shock, mountain, hill_giant];

/// The Bot's, the same way. It draws on its first turn, going second.
const BOTS: &[Make] = &[
    island, island, island, island, merfolk_of_the_pearl_trident, coral_merfolk, horned_turtle,
    island, island, island, island, coral_eel, island, fugitive_wizard, island, giant_octopus,
];
const BOTS_REST: &[Make] = &[island, coral_eel, island, fugitive_wizard, island, vodalian_soldiers];

/// How long the practice bot takes over each thing it does.
const PAUSE: Duration = Duration::from_millis(700);

const HAND: usize = 7;
const DECK: usize = 40;

/// The guided game, with your opening hand dealt and your first turn begun.
pub fn deal(your_name: &str) -> GameState {
    let mut state = GameState::new(vec![Player::new(0, your_name), Player::new(1, "Bot")]);
    for (seat, top, rest) in [(0, YOURS, YOUR_REST), (1, BOTS, BOTS_REST)] {
        for (i, make) in top.iter().chain(rest.iter().cycle()).take(DECK).enumerate() {
            if i < HAND {
                state.add_card_to_hand(seat, make());
            } else {
                state.add_card_to_library(seat, make());
            }
        }
        state.players[seat].wants_ui = true;
        // Stacked one card at a time, the library counted as cards put there
        // by its owner, who may look: the next ten draws stood in their panel.
        for card in state.players[seat].library.iter_mut() {
            card.known_to = 0;
        }
    }
    let bot = &mut state.players[1];
    (bot.life, bot.starting_life) = (BOT_LIFE, BOT_LIFE);
    state.step = TurnStep::PreCombatMain;
    state
}

/// Someone to practice on. It plays a land and what it can pay for, blocks
/// only with a creature that lives through it, and attacks where that costs it
/// nothing, except for its first attack, which is there to be blocked.
pub struct PracticeBot {
    /// Waited before each thing it does, so that it can be followed.
    pause: Duration,
    /// It has said how it attacks, or blocks, in this turn's combat.
    attacked: u32,
    blocked: u32,
    /// The turn of its first attack. Taken back, it is made again.
    first_attack: Option<u32>,
    /// Answers what the game asks, as when there are too many cards in hand.
    answers: HeuristicBot,
}

impl PracticeBot {
    /// One that can be followed.
    pub fn at_a_pace() -> Self {
        Self::new(PAUSE)
    }

    pub fn new(pause: Duration) -> Self {
        PracticeBot { pause, attacked: 0, blocked: 0, first_attack: None, answers: HeuristicBot::new() }
    }

    fn act(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        if state.is_game_over() {
            return None;
        }
        if state.pending_decision.is_some() {
            return self.answers.next_action(state, seat);
        }
        if state.player_with_priority() != seat {
            return None;
        }
        let turn = state.turn_number;
        let my_turn = state.active_player_idx == seat;
        Some(match state.step {
            _ if !state.stack.is_empty() => GameAction::PassPriority,
            TurnStep::PreCombatMain | TurnStep::PostCombatMain if my_turn => self.play_a_card(state, seat),
            TurnStep::DeclareAttackers if my_turn && self.attacked != turn => {
                self.attacked = turn;
                let attacks = self.attack(state, seat);
                if !attacks.is_empty() && self.first_attack.is_none_or(|first| first > turn) {
                    self.first_attack = Some(turn);
                }
                GameAction::DeclareAttackers(attacks)
            }
            TurnStep::DeclareBlockers if state.may_declare_blocks(seat) && self.blocked != turn => {
                self.blocked = turn;
                GameAction::DeclareBlockers(self.block(state, seat))
            }
            _ => GameAction::PassPriority,
        })
    }

    /// A land first, then the most expensive creature it can pay for, held
    /// until after an attack.
    fn play_a_card(&self, state: &GameState, seat: usize) -> GameAction {
        let hand = &state.players[seat].hand;
        let land = hand.iter().filter(|c| c.definition.is_land()).map(|c| GameAction::PlayLand(c.id));
        let attack_first = state.step == TurnStep::PreCombatMain && !self.attack(state, seat).is_empty();
        let mut spells: Vec<_> = hand.iter().filter(|c| !c.definition.is_land() && !attack_first).collect();
        spells.sort_by_key(|c| std::cmp::Reverse(c.definition.cost.cmc()));
        let spells = spells.into_iter().map(|c| GameAction::CastSpell {
            card_id: c.id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        land.chain(spells).find(|a| state.would_accept(a.clone())).unwrap_or(GameAction::PassPriority)
    }

    fn attack(&self, state: &GameState, seat: usize) -> Vec<Attack> {
        // What the hardest-hitting creature that could block deals.
        let danger = fighters(state, 1 - seat).map(|(_, power, _)| power).max().unwrap_or(0);
        let practice = self.first_attack.is_none_or(|first| first >= state.turn_number);
        fighters(state, seat)
            .filter(|&(id, power, left)| {
                let rested = state.battlefield_find(id).is_some_and(|c| !c.summoning_sick);
                rested && power > 0 && (practice || left > danger)
            })
            .map(|(attacker, ..)| Attack { attacker, target: AttackTarget::Player(1 - seat) })
            .collect()
    }

    fn block(&self, state: &GameState, seat: usize) -> Vec<(CardId, CardId)> {
        let power = |id| state.computed_permanent(id).map_or(0, |c| c.power);
        let mut attackers: Vec<_> = state.attacking().iter().map(|a| a.attacker).collect();
        attackers.sort_by_key(|id| std::cmp::Reverse(power(*id)));
        let mut free: Vec<_> = fighters(state, seat).collect();
        let mut blocks = Vec::new();
        for attacker in attackers {
            if let Some(i) = free.iter().position(|&(_, _, left)| left > power(attacker)) {
                blocks.push((free.remove(i).0, attacker));
            }
        }
        blocks
    }
}

/// `seat`'s untapped creatures: which, the damage each deals, and what kills it.
fn fighters(state: &GameState, seat: usize) -> impl Iterator<Item = (CardId, i32, i32)> + '_ {
    state
        .battlefield
        .iter()
        .filter(move |c| c.controller == seat && !c.tapped && c.definition.is_creature())
        .filter_map(|c| {
            let now = state.computed_permanent(c.id)?;
            Some((c.id, now.power, now.toughness - c.damage as i32))
        })
}

impl Bot for PracticeBot {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        let action = self.act(state, seat)?;
        let shows = !matches!(&action, GameAction::PassPriority)
            && !matches!(&action, GameAction::DeclareAttackers(a) if a.is_empty());
        if shows && !self.pause.is_zero() {
            std::thread::sleep(self.pause);
        }
        Some(action)
    }

    fn rewound(&mut self) {
        (self.attacked, self.blocked) = (0, 0);
        self.answers.rewound();
    }
}
