//! Where a choice cost a player the most, found by going through a finished game's
//! record again ([`find`]), to be tried once more ([`Mistake::judge`]).
//!
//! At each of the player's choices a bot says what it would have done. What that and
//! what they did are worth is read by playing on after each many times, over the same
//! deals of what the player couldn't see: so a card that nobody could know of is no
//! mistake, and neither is bad luck. What looks like one is read again over other
//! deals, since the largest of many readings is large by chance too.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::card::CardId;
use crate::game::{AttackTarget, GameAction, GameState, Target};

use super::game_record::{self, Line, Outcome, Recording};
use super::{Bot, ENGINE_STACK_BYTES, MctsBot};

/// How many times the game is played on, at first and to be sure.
const LOOK: u64 = 40;
const SURE: u64 = 200;
/// So much of a chance to win is worth another look, and worth telling.
const ODD: f64 = 0.06;
const LEAST: f64 = 0.08;
/// What is as good as the best.
const CLOSE: f64 = 0.03;
/// As many as are told of one game, the worst.
const MOST: usize = 5;

/// A choice that cost something.
#[derive(Clone, Serialize, Deserialize)]
pub struct Mistake {
    /// The game before it, and whose choice it was.
    pub state: Box<GameState>,
    pub seat: usize,
    pub did: GameAction,
    pub better: GameAction,
    /// Their chances to win after each.
    pub chances: [f32; 2],
}

/// What another try at it is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    pub chance: f32,
    /// As good as what the bot would have done.
    pub good: bool,
}

/// What a player did, and before what.
struct Choice {
    line: usize,
    state: GameState,
    action: GameAction,
}

/// Lands tapped before a spell are part of casting it, and the answer to a question
/// was asked for by what came before it.
fn is_a_choice(state: &GameState, action: &GameAction) -> bool {
    if state.pending_decision.is_some() {
        return false;
    }
    match action {
        GameAction::Concede | GameAction::SubmitDecision(_) => false,
        GameAction::ActivateAbility { card_id, ability_index, .. } => {
            let ability = state.battlefield_find(*card_id).and_then(|card| card.definition.activated_abilities.get(*ability_index));
            !ability.is_some_and(|one| crate::game::actions::is_mana_ability(&one.effect))
        }
        _ => true,
    }
}

/// What `seat` chose in the game, without what was taken back.
fn choices(rec: &Recording, seat: usize) -> Vec<Choice> {
    let mut found: Vec<Choice> = Vec::new();
    let took_back: Vec<usize> = rec.lines.iter().filter_map(|l| if let Line::Rewind { to, .. } = l { Some(*to) } else { None }).collect();
    let mut state = rec.start.clone();
    let mut before: Vec<(usize, GameState)> = Vec::new();
    // Before the first land was tapped for what comes now.
    let mut untapped: Option<GameState> = None;
    for (i, line) in rec.lines.iter().enumerate() {
        if took_back.contains(&i) {
            before.push((i, state.clone()));
        }
        if let Line::Rewind { to, rng } = line
            && let Some(at) = before.iter().position(|(line, _)| line == to)
        {
            state.rewind_to(before[at].1.clone());
            state.rng.reseed(*rng);
            before.truncate(at + 1);
            found.retain(|choice| choice.line < *to);
            untapped = None;
            continue;
        }
        if let Line::Action { seat: who, action, outcome, .. } = line
            && *who == seat
            && *outcome != Outcome::Rejected
        {
            if is_a_choice(&state, action) {
                let state = untapped.take().unwrap_or_else(|| state.clone());
                // One that stopped for its mana was made again right after it.
                if !found.last().is_some_and(|last| last.action == *action && last.line + 1 == i) {
                    found.push(Choice { line: i, state, action: action.clone() });
                }
            } else if state.pending_decision.is_none() && untapped.is_none() {
                untapped = Some(state.clone());
            }
        }
        // As far as this version plays it as it was played.
        if game_record::apply_line(rec, i, line, &mut state).is_err() {
            break;
        }
    }
    found
}

/// Who looks a game over: what they ask for a better play, and what plays on.
pub struct Reader<'a> {
    pub bot: &'a (dyn Fn(&GameState) -> Box<dyn Bot> + Sync),
    pub player: &'a (dyn Fn() -> MctsBot + Sync),
    /// How many choices are looked at side by side.
    pub threads: usize,
}

impl Reader<'_> {
    /// What `did` cost, if it was much.
    fn look(&self, player: &MctsBot, state: GameState, seat: usize, did: GameAction) -> Option<Mistake> {
        let better = (self.bot)(&state).next_action(&state, seat).filter(|better| *better != did)?;
        let read = |action: &GameAction, deals| player.chance_after(&state, seat, action, deals);
        let both = |deals: std::ops::Range<u64>| Some((read(&did, deals.clone())?, read(&better, deals)?));
        both(0..LOOK).filter(|(had, best)| best - had >= ODD)?;
        let (had, best) = both(LOOK..LOOK + SURE).filter(|(had, best)| best - had >= LEAST)?;
        Some(Mistake { state: Box::new(state), seat, did, better, chances: [had as f32, best as f32] })
    }
}

/// The choices of `seat` that cost it most, the worst first. `going` hears how many
/// choices were looked at and how many there are, and says whether to go on.
pub fn find(rec: &Recording, seat: usize, reader: &Reader, going: &(dyn Fn(usize, usize) -> bool + Sync)) -> Vec<Mistake> {
    let choices = choices(rec, seat);
    let many = choices.len();
    let left = Mutex::new(VecDeque::from(choices));
    let (seen, stopped) = (AtomicUsize::new(0), AtomicBool::new(!going(0, many)));
    let found = Mutex::new(Vec::new());
    let work = || {
        let player = (reader.player)();
        while !stopped.load(Ordering::Relaxed)
            && let Some(Choice { state, action, .. }) = { left.lock().unwrap().pop_front() }
        {
            if let Some(mistake) = reader.look(&player, state, seat, action) {
                found.lock().unwrap().push(mistake);
            }
            if !going(seen.fetch_add(1, Ordering::Relaxed) + 1, many) {
                stopped.store(true, Ordering::Relaxed);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..reader.threads.max(1) {
            let thread = std::thread::Builder::new().name("crab-mistakes".into()).stack_size(ENGINE_STACK_BYTES);
            // One thread fewer is only slower.
            let _ = thread.spawn_scoped(scope, work);
        }
    });
    the_worst(found.into_inner().unwrap())
}

/// Not seeing something is often the same mistake all turn long: one for each turn.
fn the_worst(mut found: Vec<Mistake>) -> Vec<Mistake> {
    found.sort_by(|a, b| b.cost().total_cmp(&a.cost()));
    let mut turns = Vec::new();
    found.retain(|one| {
        let new = !turns.contains(&one.state.turn_number);
        turns.push(one.state.turn_number);
        new
    });
    found.truncate(MOST);
    found
}

impl Mistake {
    pub fn cost(&self) -> f32 {
        self.chances[1] - self.chances[0]
    }

    /// Whether to do that here is to choose something: not to tap a land for it.
    pub fn is_a_try(&self, action: &GameAction) -> bool {
        is_a_choice(&self.state, action)
    }

    /// What `tried` in its place is worth. `None`: it can't be done there.
    pub fn judge(&self, reader: &MctsBot, tried: &GameAction) -> Option<Verdict> {
        let known = [(&self.did, self.chances[0]), (&self.better, self.chances[1])];
        let chance = match known.into_iter().find(|(action, _)| *action == tried) {
            Some((_, chance)) => chance,
            None => reader.chance_after(&self.state, self.seat, tried, LOOK..LOOK + SURE)? as f32,
        };
        Some(Verdict { chance, good: f64::from(chance) >= f64::from(self.chances[1]) - CLOSE })
    }

    /// `action` in words, as a thing to do here.
    pub fn say(&self, action: &GameAction) -> String {
        say(&self.state, self.seat, action)
    }
}

/// "attack with Grizzly Bears", "cast Shock on Old Tobias", "do nothing".
pub fn say(state: &GameState, seat: usize, action: &GameAction) -> String {
    let name = |id: CardId| state.find_card_anywhere(id).map_or("a card", |card| card.definition.name).to_string();
    let who = |player: usize| if player == seat { "yourself".to_string() } else { state.players[player].name.clone() };
    let several = |names: Vec<String>| match &names[..] {
        [] => String::new(),
        [one] => one.clone(),
        [some @ .., last] => format!("{} and {last}", some.join(", ")),
    };
    match action {
        GameAction::PassPriority if state.active_player_idx == seat && state.stack.is_empty() => "play nothing more".into(),
        GameAction::PassPriority => "do nothing".into(),
        GameAction::DeclareAttackers(attacks) if attacks.is_empty() => "not attack".into(),
        GameAction::DeclareAttackers(attacks) => {
            let walkers = attacks.iter().filter(|a| !matches!(a.target, AttackTarget::Player(_))).count();
            let at = if walkers == attacks.len() { ", at a planeswalker" } else { "" };
            format!("attack with {}{at}", several(attacks.iter().map(|a| name(a.attacker)).collect()))
        }
        GameAction::DeclareBlockers(blocks) if blocks.is_empty() => "not block".into(),
        GameAction::DeclareBlockers(blocks) => {
            several(blocks.iter().map(|(blocker, attacker)| format!("block {} with {}", name(*attacker), name(*blocker))).collect())
        }
        action => {
            let what = super::hint::imperative(&super::undo::action_label(state, action));
            let json = serde_json::to_value(action).unwrap_or_default();
            let target = json.as_object().and_then(|one| one.values().next()?.get("target").cloned());
            let on = target.and_then(|target| serde_json::from_value::<Option<Target>>(target).ok().flatten());
            match on {
                Some(Target::Player(player)) => format!("{what} on {}", who(player)),
                Some(Target::Permanent(id)) => format!("{what} on {}", name(id)),
                None => what,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::server::{HeuristicBot, MctsConfig};

    fn record(start: &GameState, actions: &[(usize, GameAction)]) -> Recording {
        let mut state = start.clone();
        let mut lines = Vec::new();
        for (seat, action) in actions {
            let result = state.perform_action(action.clone());
            assert!(result.is_ok(), "{action:?}: {:?}", result.err());
            lines.push(Line::Action { seat: *seat, rng: 1, action: action.clone(), outcome: Outcome::Accepted });
        }
        Recording { players: vec!["Ann".into(), "Bot".into()], human_seats: vec![0], table: None, start: start.clone(), lines }
    }

    fn reader() -> MctsBot {
        MctsBot::new(MctsConfig { horizon_turns: 3, search_threads: 1, ..MctsConfig::default() })
    }

    /// Whoever passes with the last points of damage in hand made a mistake, and to
    /// cast it is what is told. Whoever holds a land that does nothing didn't.
    #[test]
    fn the_last_points_were_there() {
        let mut start = Board::read("You: 2 life\n3 Mountain\nHand\n1 Lightning Bolt\nOpponent: 3 life\n3 Forest\n2 Grizzly Bears\n1 Craw Wurm").unwrap().deal().unwrap();
        start.players[1].name = "Bot".into();
        let bolt = start.players[0].hand[0].id;
        let rec = record(&start, &[(0, GameAction::PassPriority), (1, GameAction::PassPriority)]);
        let who = Reader { bot: &|_| Box::new(HeuristicBot::new()), player: &reader, threads: 2 };
        let find = |rec: &Recording| find(rec, 0, &who, &|_, _| true);
        let found = find(&rec);
        assert_eq!(found.len(), 1);
        let mistake = &found[0];
        assert_eq!(mistake.say(&mistake.better), "cast Lightning Bolt on Bot");
        assert_eq!(mistake.say(&mistake.did), "play nothing more");
        assert!(mistake.chances[1] > 0.95 && mistake.cost() > 0.2, "{:?}", mistake.chances);
        let kept: Mistake = serde_json::from_str(&serde_json::to_string(mistake).unwrap()).unwrap();
        let cast = |target| GameAction::CastSpell { card_id: bolt, target: Some(target), additional_targets: vec![], mode: None, x_value: None };
        assert!(kept.judge(&reader(), &cast(Target::Player(1))).unwrap().good);
        assert!(!kept.judge(&reader(), &GameAction::PassPriority).unwrap().good);
        let bear = start.battlefield.iter().find(|card| card.definition.name == "Grizzly Bears").unwrap().id;
        assert!(!kept.judge(&reader(), &cast(Target::Permanent(bear))).unwrap().good);
        assert_eq!(kept.judge(&reader(), &cast(Target::Permanent(CardId(9999)))), None);

        let rec = record(&start, &[(0, cast(Target::Player(1)))]);
        assert!(find(&rec).is_empty());
    }

    /// What was taken back wasn't done, and lands tapped for a spell belong to it.
    #[test]
    fn choices_are_told_from_the_rest() {
        let start = Board::read("You: 20 life\n1 Mountain\nHand\n1 Shock\nOpponent: 20 life\n1 Grizzly Bears").unwrap().deal().unwrap();
        let (mountain, shock) = (start.battlefield[0].id, start.players[0].hand[0].id);
        let tap = GameAction::ActivateAbility { card_id: mountain, ability_index: 0, target: None, additional_targets: vec![], mode: None, x_value: None };
        let cast = GameAction::CastSpell { card_id: shock, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
        let mut rec = record(&start, &[(0, GameAction::PassPriority)]);
        rec.lines.push(Line::Rewind { to: 0, rng: 1 });
        rec.lines.extend(record(&start, &[(0, tap), (0, cast.clone())]).lines);
        let found = choices(&rec, 0);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].line, found[0].action == cast, found[0].state.battlefield[0].tapped), (3, true, false));
    }
}
