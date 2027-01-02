//! The tables of the lessons: every deck in a fixed order, and the opponents
//! that play the others.
//!
//! The order is the lesson plan. Followed turn by turn, the first game brings
//! up a land, a creature, an attack to block, a creature to remove, an attack
//! of one's own, a blocker that calls for a trick, and a last attack that wins:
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
//! The others begin in the middle of a game, where what they are about comes up
//! at once. Each deck is one color, so that what pays for a card is never a
//! choice.

use std::time::Duration;

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog::*;
use crabomination::game::{Attack, AttackTarget, GameAction, GameState, Target, TurnStep};
use crabomination::player::Player;
use crabomination::server::bot::{Bot, HeuristicBot};

use super::Kind;

type Make = fn() -> CardDefinition;

/// How long the practice bots take over each thing they do.
pub(crate) const PAUSE: Duration = Duration::from_millis(700);

const HAND: usize = 7;
const DECK: usize = 40;

/// One player's place at a lesson's table.
struct Seat {
    name: &'static str,
    life: i32,
    /// On the table already, ready to be used.
    board: &'static [Make],
    /// How many of `top` are in hand.
    hand: usize,
    /// The cards from the top: the hand, and then the draws.
    top: &'static [Make],
    /// What the deck goes on with, over and over.
    rest: &'static [Make],
}

/// The first game, whole and from the start.
const FIRST: &[Seat] = &[
    Seat {
        name: "",
        life: 20,
        board: &[],
        hand: HAND,
        top: &[
            mountain, mountain, mountain, swab_goblin, defiant_khenra, goblin_piker, hill_giant,
            mountain, shock, brute_strength, mountain, hill_giant, shock, mountain,
        ],
        rest: &[goblin_piker, mountain, swab_goblin, shock, mountain, hill_giant],
    },
    Seat {
        name: "Bot",
        // Less than the usual 20, to keep the game short.
        life: 10,
        board: &[],
        // It draws on its first turn, going second.
        hand: HAND,
        top: &[
            island, island, island, island, merfolk_of_the_pearl_trident, coral_merfolk, horned_turtle,
            island, island, island, island, coral_eel, island, fugitive_wizard, island, giant_octopus,
        ],
        rest: &[island, coral_eel, island, fugitive_wizard, island, vodalian_soldiers],
    },
];

/// Answers: the Bot casts a Hill Giant to counter, then a Shock to save a
/// creature from, then another creature to counter. A card to draw at the end of
/// its turn with what is left over.
const ANSWERS: &[Seat] = &[
    Seat {
        name: "",
        life: 20,
        board: &[island, island, island, wind_drake],
        hand: 5,
        top: &[
            island, island, essence_scatter, dive_down, opt,
            wind_drake, wind_drake, essence_scatter, island, island, opt, dive_down,
        ],
        rest: &[wind_drake, island, essence_scatter, island, opt, dive_down],
    },
    Seat {
        name: "Bot",
        life: 10,
        board: &[mountain, mountain, mountain, mountain],
        hand: 3,
        top: &[hill_giant, mountain, mountain, mountain, shock, hill_giant, mountain, goblin_piker, mountain],
        rest: &[hill_giant, mountain, shock, mountain, goblin_piker],
    },
];

/// Combat: a flyer and a first striker to attack with, a creature that takes two
/// to block, one to beat with a trick, and a way over two blockers to win.
const COMBAT: &[Seat] = &[
    Seat {
        name: "",
        life: 20,
        board: &[plains, plains, plains, plains, suntail_hawk, youthful_knight],
        hand: 4,
        top: &[
            plains, silvercoat_lion, silvercoat_lion, plains,
            plains, mighty_leap, mighty_leap, plains, silvercoat_lion, mighty_leap,
        ],
        rest: &[silvercoat_lion, plains, mighty_leap, plains, suntail_hawk],
    },
    Seat {
        name: "Bot",
        life: 10,
        board: &[forest, forest, forest, forest, grizzly_bears],
        hand: 3,
        top: &[centaur_courser, forest, forest, forest, centaur_courser, spined_wurm, forest, forest],
        rest: &[centaur_courser, forest, grizzly_bears, forest, spined_wurm],
    },
];

/// Commander: a commander cast for the second time, killed, cast again, and sent
/// at the one of the three who can't take another hit from it; then a wall out of
/// the way, and the last two at once.
const COMMANDER: &[Seat] = &[
    Seat {
        name: "",
        life: 31,
        board: &[swamp, swamp, swamp, swamp, swamp, swamp, swamp],
        hand: 4,
        top: &[swamp, swamp, murder, zombie_goliath, swamp, swamp, swamp, zombie_goliath, murder, swamp],
        rest: &[walking_corpse, swamp, zombie_goliath, swamp, murder],
    },
    Seat {
        name: "Red Bot",
        life: 9,
        board: &[mountain, mountain, mountain, mountain, wall_of_stone],
        hand: 2,
        top: &[lightning_bolt, mountain, mountain, mountain, mountain, mountain, mountain, goblin_piker, hill_giant],
        rest: &[mountain, hill_giant, mountain, goblin_piker],
    },
    Seat {
        name: "Green Bot",
        life: 27,
        board: &[forest, forest, forest, forest, forest],
        hand: 1,
        top: &[forest, forest, forest, forest, forest, forest, grizzly_bears, centaur_courser],
        rest: &[forest, centaur_courser, forest, grizzly_bears],
    },
    Seat {
        name: "Blue Bot",
        life: 4,
        board: &[island, island, island, island, island],
        hand: 1,
        top: &[island, island, island, island, island, island, coral_merfolk, horned_turtle],
        rest: &[island, coral_eel, island, vodalian_soldiers],
    },
];

/// Yargle hit the Green Bot twice before we came in.
const HIT_BEFORE: (usize, u32) = (2, 18);

fn seats(kind: Kind) -> &'static [Seat] {
    match kind {
        Kind::First => FIRST,
        Kind::Answers => ANSWERS,
        Kind::Combat => COMBAT,
        Kind::Commander => COMMANDER,
    }
}

/// The table of a lesson, with your opening hand dealt and your turn begun.
pub fn deal(kind: Kind, your_name: &str) -> GameState {
    let seats = seats(kind);
    let name = |i: usize| if i == 0 { your_name } else { seats[i].name };
    let mut state = GameState::new((0..seats.len()).map(|i| Player::new(i, name(i))).collect());
    if kind == Kind::Commander {
        state.apply_format(crabomination::format::Format::Commander);
        let commander = state.seat_commanders(0, vec![yargle_glutton_of_urborg()])[0];
        state.commander_cast_count.insert(commander, 1);
        let (whom, damage) = HIT_BEFORE;
        state.record_commander_damage(whom, commander, damage);
    }
    for (i, seat) in seats.iter().enumerate() {
        for make in seat.board {
            let id = state.add_card_to_battlefield(i, make());
            state.clear_sickness(id);
        }
        for (n, make) in seat.top.iter().chain(seat.rest.iter().cycle()).take(DECK).enumerate() {
            if n < seat.hand {
                state.add_card_to_hand(i, make());
            } else {
                state.add_card_to_library(i, make());
            }
        }
        let player = &mut state.players[i];
        player.wants_ui = true;
        (player.life, player.starting_life) = (seat.life, seat.life);
        // Stacked one card at a time, the library counted as cards put there
        // by its owner, who may look: the next ten draws stood in their panel.
        for card in player.library.iter_mut() {
            card.known_to = 0;
        }
    }
    if kind != Kind::First {
        // Four turns each have gone by.
        state.turn_number = 4 * seats.len() as u32 + 1;
    }
    state.step = TurnStep::PreCombatMain;
    state
}

/// Someone to practice on. It plays a land and what it can pay for, burns a
/// creature it can kill, blocks only with a creature that lives through it, and
/// attacks where that costs it nothing, except for its first attack in the first
/// game, which is there to be blocked.
pub struct PracticeBot {
    kind: Kind,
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
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn at_a_pace(kind: Kind) -> Self {
        Self::new(kind, PAUSE)
    }

    pub fn new(kind: Kind, pause: Duration) -> Self {
        PracticeBot { kind, pause, attacked: 0, blocked: 0, first_attack: None, answers: HeuristicBot::new() }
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

    /// A land first, then a spell that kills something, then the most expensive
    /// creature it can pay for, held until after an attack.
    fn play_a_card(&self, state: &GameState, seat: usize) -> GameAction {
        let hand = &state.players[seat].hand;
        let land = hand.iter().filter(|c| c.definition.is_land()).map(|c| GameAction::PlayLand(c.id));
        let attack_first = state.step == TurnStep::PreCombatMain && !self.attack(state, seat).is_empty();
        let cast = |card_id, target| GameAction::CastSpell {
            card_id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        let burns = hand.iter().filter_map(|c| {
            let at = worth_burning(state, seat, super::coach::damage_of(c.definition.name)?)?;
            Some(cast(c.id, Some(Target::Permanent(at))))
        });
        let mut spells: Vec<_> = hand.iter().filter(|c| c.definition.is_creature() && !attack_first).collect();
        spells.sort_by_key(|c| std::cmp::Reverse(c.definition.cost.cmc()));
        let spells = spells.into_iter().map(|c| cast(c.id, None));
        land.chain(burns).chain(spells).find(|a| state.would_accept(a.clone())).unwrap_or(GameAction::PassPriority)
    }

    fn attack(&self, state: &GameState, seat: usize) -> Vec<Attack> {
        // Whoever's hardest-hitting creature that could block deals least.
        let danger = |foe| fighters(state, foe).map(|(_, power, _)| power).max().unwrap_or(0);
        let n = state.players.len();
        let foes = (1..n).map(|i| (seat + i) % n).filter(|foe| state.players[*foe].is_alive());
        let Some((danger, foe)) = foes.map(|foe| (danger(foe), foe)).min_by_key(|(danger, _)| *danger) else {
            return vec![];
        };
        let practice =
            self.kind == Kind::First && self.first_attack.is_none_or(|first| first >= state.turn_number);
        fighters(state, seat)
            .filter(|&(id, power, left)| {
                let rested = state.battlefield_find(id).is_some_and(|c| !c.summoning_sick);
                rested && power > 0 && (practice || left > danger)
            })
            .map(|(attacker, ..)| Attack { attacker, target: AttackTarget::Player(foe) })
            .collect()
    }

    fn block(&self, state: &GameState, seat: usize) -> Vec<(CardId, CardId)> {
        let power = |id| state.computed_permanent(id).map_or(0, |c| c.power);
        let mut attackers: Vec<_> = state
            .attacking()
            .iter()
            .filter(|a| a.target == AttackTarget::Player(seat))
            .map(|a| a.attacker)
            .collect();
        attackers.sort_by_key(|id| std::cmp::Reverse(power(*id)));
        let mut free: Vec<_> = fighters(state, seat).collect();
        let mut blocks = Vec::new();
        for attacker in attackers {
            let stops = |&(id, _, left): &(CardId, i32, i32)| {
                left > power(attacker) && state.blocker_can_block_attacker(id, attacker)
            };
            if let Some(i) = free.iter().position(stops) {
                blocks.push((free.remove(i).0, attacker));
            }
        }
        blocks
    }
}

/// The best creature of anyone else's that `damage` kills.
fn worth_burning(state: &GameState, seat: usize, damage: i32) -> Option<CardId> {
    let kills = state.battlefield.iter().filter(|c| c.controller != seat && c.definition.is_creature());
    kills
        .filter_map(|c| {
            let now = state.computed_permanent(c.id)?;
            (now.toughness - c.damage as i32 <= damage).then_some((now.power, c.id))
        })
        .max_by_key(|(power, id)| (*power, std::cmp::Reverse(id.0)))
        .map(|(_, id)| id)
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

    fn plays_to_win(&self) -> bool {
        false
    }
}
