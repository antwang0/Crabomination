//! A bot that plays like someone ([`crate::characters`]): which attacks it makes
//! depends on who it is, and it has something to say.
//!
//! Whichever bot thinks, it decides on everything. Only the attack is looked over
//! once more here, for a real character to show: a reckless one sends whatever wouldn't
//! die for nothing, a careful one keeps some at home, and a vengeful one turns on
//! whoever hurt it last.

use crate::card::{CardId, CardInstance};
use crate::characters::{Manner, Moment, Style};
use crate::game::types::{Attack, AttackTarget};
use crate::game::{GameAction, GameState, TurnStep};
use crate::player::Player;

use super::Bot;
use super::bot::BotStep;

/// Somebody notices when so much of their life goes at once, at least.
const HURTS: i32 = 5;
/// Such power is worth a word.
const BIG: i32 = 6;
/// So few life is almost none.
const LOW: i32 = 5;
/// No more than so many are sent after those the bot chose, each of which is tried out.
const MORE: usize = 8;

/// `bot`, if whoever its seat is named after plays in a way of their own.
pub fn in_character(bot: Box<dyn Bot>, label: &str) -> Box<dyn Bot> {
    match crate::characters::manner(label) {
        Some(manner) => Box::new(InCharacter { bot, manner, seen: None, grudge: None, angry: false, spoke: None, said: 0 }),
        None => bot,
    }
}

struct InCharacter {
    bot: Box<dyn Bot>,
    manner: Manner,
    /// The table when it last looked.
    seen: Option<Seen>,
    /// Who hurt it last,
    grudge: Option<usize>,
    /// since its last attack.
    angry: bool,
    /// The turn it last said something in.
    spoke: Option<u32>,
    /// Of what is only said once, what has been: a bit for each.
    said: u8,
}

struct Seen {
    life: Vec<i32>,
    /// How many creatures it has,
    creatures: usize,
    /// and the big ones there are, anyone's.
    big: Vec<CardId>,
}

impl Seen {
    fn of(state: &GameState, seat: usize) -> Self {
        let creatures = state.battlefield.iter().filter(|c| c.definition.is_creature());
        Seen {
            life: (0..state.players.len()).map(|p| state.effective_life(p)).collect(),
            creatures: creatures.clone().filter(|c| c.controller == seat).count(),
            big: creatures.filter(|c| c.definition.power >= BIG).map(|c| c.id).collect(),
        }
    }
}

const HELLO: u8 = 1;
const LOW_ONCE: u8 = 2;
const THEIR_LOW: u8 = 4;
const END: u8 = 8;

impl InCharacter {
    /// What it has to say about what happened since it last looked, and whom it is angry with.
    fn look(&mut self, state: &GameState, seat: usize) -> Option<&'static str> {
        let now = Seen::of(state, seat);
        let before = self.seen.replace(now);
        let now = self.seen.as_ref()?;
        let us = |p: usize| state.same_team(p, seat);
        let mut once = |bit: u8| {
            let first = self.said & bit == 0;
            self.said |= bit;
            first
        };
        let out = !state.players[seat].is_alive();
        if out || state.is_game_over() {
            let won = !out && state.game_over.is_some_and(|winner| winner.is_some_and(us));
            let moment = if won { Moment::Won } else { Moment::Lost };
            let drawn = !out && state.game_over == Some(None);
            return (once(END) && !drawn).then(|| self.manner.line(moment, 0)).flatten();
        }
        let table = state.players.len();
        let Some(before) = before else {
            // One of several is enough to greet the table.
            let greets = state.turn_number <= 1 && (table == 2 || seat.is_multiple_of(2)) && once(HELLO);
            return if greets { self.manner.line(Moment::Hello, 0) } else { None };
        };
        let whose = state.active_player_idx;
        let lost = |p: usize| before.life[p] - now.life[p];
        let new_big = |c: &&CardInstance| now.big.contains(&c.id) && !before.big.contains(&c.id);
        let arrived = state.battlefield.iter().find(new_big);

        let mut moment = None;
        if lost(seat) > 0 && !us(whose) {
            self.grudge = Some(whose);
            self.angry = true;
        }
        if now.life[seat] <= LOW && lost(seat) > 0 && once(LOW_ONCE) {
            moment = Some((Moment::Low, 1));
        } else if before.creatures >= now.creatures + 3 {
            moment = Some((Moment::Wiped, 1));
        } else if lost(seat) >= HURTS && !us(whose) {
            moment = Some((Moment::Hurt, 2));
        } else if let Some(them) = (0..table).filter(|&p| !us(p) && state.players[p].is_alive()).max_by_key(|&p| lost(p)) {
            if now.life[them] <= LOW && lost(them) > 0 && us(whose) && once(THEIR_LOW) {
                moment = Some((Moment::TheirLow, 1));
            } else if lost(them) >= HURTS && whose == seat {
                moment = Some((Moment::Hits, 2));
            } else if let Some(big) = arrived {
                moment = Some(if big.controller == seat { (Moment::Big, 2) } else { (Moment::TheirBig, 3) });
            }
        }
        let (moment, one_in) = moment?;
        // Not every time, and not the whole table at once.
        let pick = state.turn_number as usize * 7 + seat * 5 + moment as usize * 3;
        let one_in = if table > 2 { one_in + 1 } else { one_in };
        let quiet = self.spoke.is_some_and(|turn| state.turn_number < turn + 2);
        if quiet || !pick.is_multiple_of(one_in) {
            return None;
        }
        self.manner.line(moment, pick / one_in)
    }

    /// The attack it makes, where its bot would make `theirs`.
    fn attack(&mut self, state: &GameState, seat: usize, theirs: Vec<Attack>) -> Vec<Attack> {
        let mine = match self.manner.style {
            Style::Reckless => with_more(state, seat, &theirs, None),
            Style::Careful => with_some_at_home(state, seat, &theirs),
            Style::Vengeful => match self.grudge.filter(|&them| state.players[them].is_alive()) {
                // Whom else, in a duel: it only shows in how hard it hits back.
                Some(_) if state.players.len() == 2 && self.angry => with_more(state, seat, &theirs, None),
                Some(them) if state.players.len() > 2 && state.attackable_players_for(seat).contains(&them) => {
                    let at_them = theirs.iter().map(|attack| match attack.target {
                        AttackTarget::Player(_) => Attack { target: AttackTarget::Player(them), ..*attack },
                        _ => *attack,
                    });
                    let worth_it = |attack: &Attack| !dies_for_nothing(state, attack);
                    let at_them: Vec<Attack> = at_them.filter(worth_it).collect();
                    with_more(state, seat, &at_them, Some(them))
                }
                _ => theirs.clone(),
            },
        };
        self.angry = false;
        let changed = mine != theirs && !(mine.is_empty() && theirs.is_empty());
        if changed && state.would_accept(GameAction::DeclareAttackers(mine.clone())) { mine } else { theirs }
    }
}

/// `attacks`, and whichever others wouldn't die for nothing, at `whom` or whoever they are at.
fn with_more(state: &GameState, seat: usize, attacks: &[Attack], whom: Option<usize>) -> Vec<Attack> {
    let mut all = attacks.to_vec();
    let at = attacks.iter().find_map(|attack| match attack.target {
        AttackTarget::Player(p) => Some(p),
        _ => None,
    });
    let weakest = || state.attackable_players_for(seat).into_iter().min_by_key(|&p| state.effective_life(p));
    let Some(whom) = whom.or(at).or_else(weakest) else { return all };
    let there = |c: &&CardInstance| c.controller == seat && c.definition.is_creature() && !c.tapped && c.power() > 0;
    let more = state.battlefield.iter().filter(there).filter(|c| !attacks.iter().any(|a| a.attacker == c.id));
    let more = more.map(|c| Attack { attacker: c.id, target: AttackTarget::Player(whom) });
    let more: Vec<Attack> = more.filter(|attack| !dies_for_nothing(state, attack)).take(MORE).collect();
    for attack in more {
        all.push(attack);
        if !state.would_accept(GameAction::DeclareAttackers(all.clone())) {
            all.pop();
        }
    }
    all
}

/// `attacks` without the weakest of them, until half as many are at home as the most
/// anyone could come back with. Not where they win the game.
fn with_some_at_home(state: &GameState, seat: usize, attacks: &[Attack]) -> Vec<Attack> {
    let power = |id: CardId| state.battlefield.find_by_id(id).map_or(0, |c| computed(state, c).0);
    let finishes = |whom: usize| {
        let at_them = attacks.iter().filter(|a| a.target == AttackTarget::Player(whom));
        at_them.map(|a| power(a.attacker).max(0)).fold(0, i32::saturating_add) >= state.effective_life(whom)
    };
    let foes: Vec<usize> = (0..state.players.len()).filter(|&p| !state.same_team(p, seat) && state.players[p].is_alive()).collect();
    if foes.iter().any(|&p| finishes(p)) {
        return attacks.to_vec();
    }
    let creatures = |of: usize| state.battlefield.iter().filter(move |c| c.controller == of && c.definition.is_creature());
    let coming = foes.iter().map(|&p| creatures(p).filter(|c| c.power() > 0).count()).max().unwrap_or(0);
    let stays = |c: &CardInstance| !attacks.iter().any(|a| a.attacker == c.id) || c.has_keyword(&crate::card::Keyword::Vigilance);
    let home = creatures(seat).filter(|c| !c.tapped && stays(c)).count();
    let mut left = attacks.to_vec();
    left.sort_by_key(|a| std::cmp::Reverse(power(a.attacker)));
    for _ in home..coming.div_ceil(2) {
        let Some(at) = left.iter().rposition(|a| state.battlefield.find_by_id(a.attacker).is_some_and(|c| !stays(c))) else { break };
        left.remove(at);
    }
    left
}

fn computed(state: &GameState, card: &CardInstance) -> (i32, i32) {
    state.computed_permanent_on(card).map_or_else(|| (card.power(), card.toughness()), |c| (c.power, c.toughness))
}

/// Whether someone it goes at can block and kill it, and has theirs after that.
fn dies_for_nothing(state: &GameState, attack: &Attack) -> bool {
    let AttackTarget::Player(whom) = attack.target else { return false };
    let Some(card) = state.battlefield.find_by_id(attack.attacker) else { return true };
    let (power, toughness) = computed(state, card);
    let flies = card.has_keyword(&crate::card::Keyword::Flying);
    let theirs = state.battlefield.iter().filter(|c| c.controller == whom && !c.tapped && c.definition.is_creature());
    theirs.into_iter().any(|c| {
        use crate::card::Keyword::{Flying, Reach};
        let blocks = !flies || c.has_keyword(&Flying) || c.has_keyword(&Reach);
        let (their_power, their_toughness) = computed(state, c);
        blocks && their_power >= toughness && their_toughness > power
    })
}

impl Bot for InCharacter {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        let action = self.bot.next_action(state, seat)?;
        let theirs = match &action {
            GameAction::DeclareAttackers(attacks) => attacks.clone(),
            // It would rather not attack.
            GameAction::PassPriority
                if state.step == TurnStep::DeclareAttackers && state.active_player_idx == seat && !state.attack_is_in() =>
            {
                Vec::new()
            }
            _ => return Some(action),
        };
        let mine = self.attack(state, seat, theirs.clone());
        Some(if mine == theirs { action } else { GameAction::DeclareAttackers(mine) })
    }

    fn next_action_settled(&mut self, state: &GameState, seat: usize) -> Option<BotStep> {
        self.next_action(state, seat).map(BotStep::plain)
    }

    fn push_seat_flags(&self, player: &mut Player) {
        self.bot.push_seat_flags(player);
    }

    fn plays_to_win(&self) -> bool {
        self.bot.plays_to_win()
    }

    fn rewound(&mut self) {
        // What is undone didn't hurt.
        (self.seen, self.angry) = (None, false);
        self.said |= HELLO;
        self.bot.rewound();
    }

    fn says(&mut self, state: &GameState, seat: usize) -> Option<&'static str> {
        let line = self.look(state, seat)?;
        self.spoke = Some(state.turn_number);
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube::CardFactory;
    use crate::catalog;
    use crate::game::multi_player_game;

    /// Makes the attacks it is given.
    struct Plain(Vec<Attack>);
    impl Bot for Plain {
        fn next_action(&mut self, state: &GameState, _: usize) -> Option<GameAction> {
            let attacks = state.step == TurnStep::DeclareAttackers && !self.0.is_empty();
            Some(if attacks { GameAction::DeclareAttackers(self.0.clone()) } else { GameAction::PassPriority })
        }
    }

    fn attacks(of: &[(CardId, usize)]) -> Vec<Attack> {
        of.iter().map(|&(attacker, whom)| Attack { attacker, target: AttackTarget::Player(whom) }).collect()
    }

    fn declared(bot: &mut dyn Bot, state: &GameState) -> Vec<Attack> {
        match bot.next_action(state, 0) {
            Some(GameAction::DeclareAttackers(attacks)) => attacks,
            Some(GameAction::PassPriority) => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    /// `seats` at the table, the first of them attacking.
    fn table(seats: usize, mine: &[CardFactory], theirs: &[CardFactory]) -> (GameState, Vec<CardId>) {
        let mut state = multi_player_game(seats);
        for seat in 0..seats {
            (0..10).for_each(|_| _ = state.add_card_to_library(seat, catalog::forest()));
        }
        let ids = mine.iter().map(|card| {
            let id = state.add_card_to_battlefield(0, card());
            state.clear_sickness(id);
            id
        });
        let ids = ids.collect();
        theirs.iter().for_each(|card| _ = state.add_card_to_battlefield(1, card()));
        state.step = TurnStep::DeclareAttackers;
        (state, ids)
    }

    #[test]
    fn the_reckless_send_whatever_would_not_die_for_nothing() {
        let (state, ids) = table(2, &[catalog::grizzly_bears, catalog::serra_angel, catalog::llanowar_elves], &[catalog::hill_giant]);
        let mut bot = in_character(Box::new(Plain(vec![])), "Pip");
        // A Hill Giant eats a bear and an elf, and can't reach the angel.
        assert_eq!(declared(&mut *bot, &state), attacks(&[(ids[1], 1)]));
        let mut plain = in_character(Box::new(Plain(vec![])), "Ann");
        assert_eq!(declared(&mut *plain, &state), []);
        let (open, ids) = table(2, &[catalog::grizzly_bears, catalog::llanowar_elves], &[]);
        assert_eq!(declared(&mut *bot, &open), attacks(&[(ids[0], 1), (ids[1], 1)]));
    }

    #[test]
    fn the_careful_keep_some_at_home_unless_they_win() {
        let bears = [catalog::grizzly_bears as CardFactory; 4];
        let (mut state, ids) = table(2, &bears, &bears);
        let all: Vec<_> = ids.iter().map(|&id| (id, 1)).collect();
        let bot = |attack: &[(CardId, usize)]| in_character(Box::new(Plain(attacks(attack))), "Bastian: Bears (G)");
        assert_eq!(declared(&mut *bot(&all), &state).len(), 2);
        assert_eq!(declared(&mut *bot(&all[..2]), &state).len(), 2, "two are at home already");
        state.players[1].life = 8;
        assert_eq!(declared(&mut *bot(&all), &state).len(), 4);
    }

    #[test]
    fn the_vengeful_go_for_whoever_hurt_them_last() {
        let (mut state, ids) = table(3, &[catalog::grizzly_bears, catalog::hill_giant], &[]);
        let mut bot = in_character(Box::new(Plain(attacks(&[(ids[0], 1)]))), "Sable");
        bot.says(&state, 0);
        assert_eq!(declared(&mut *bot, &state), attacks(&[(ids[0], 1)]));
        state.active_player_idx = 2;
        state.players[0].life -= 3;
        bot.says(&state, 0);
        state.active_player_idx = 0;
        assert_eq!(declared(&mut *bot, &state), attacks(&[(ids[0], 2), (ids[1], 2)]));
    }

    #[test]
    fn a_bot_says_what_it_thinks_of_it_but_not_all_the_time() {
        let (mut state, _) = table(2, &[], &[]);
        state.turn_number = 1;
        let mut bot = in_character(Box::new(Plain(vec![])), "Pip");
        assert_eq!(bot.says(&state, 0), Some("Hi! Hi! Let's fight!"));
        let mut said = Vec::new();
        state.players[0].life = 40;
        for turn in 2..12 {
            state.turn_number = turn;
            state.active_player_idx = 1;
            state.players[0].life -= 3;
            said.extend(bot.says(&state, 0).map(|_| turn));
            state.players[0].life -= if turn < 5 { 6 } else { 0 };
            said.extend(bot.says(&state, 0).map(|_| turn));
        }
        assert!((1..=5).contains(&said.len()) && said.windows(2).all(|two| two[1] >= two[0] + 2), "{said:?}");
        state.game_over = Some(Some(1));
        assert_eq!((bot.says(&state, 0), bot.says(&state, 0)), (Some("Aww. One more!"), None));
        assert_eq!(in_character(Box::new(Plain(vec![])), "Ann").says(&state, 0), None);
    }
}
