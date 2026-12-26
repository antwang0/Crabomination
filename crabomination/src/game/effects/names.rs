//! What a card's name is made of (words, letters), choosing a letter, and the
//! dice an un-card rolls differently.

use super::EffectContext;
use crate::card::CardId;
use crate::effect::{Effect, ScratchBinding, Selector, StaticEffect};
use crate::game::types::{GameError, GameEvent};
use crate::game::GameState;

/// Words in a name; "hyphenated words are one word".
pub(crate) fn words(name: &str) -> usize {
    name.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

fn letter(index: u8) -> char {
    char::from(b'a' + index.clamp(1, 26) - 1)
}

/// How often letter `index` (A = 1) appears in `name`.
pub(crate) fn letters(name: &str, index: u8) -> usize {
    name.chars().filter(|c| c.to_ascii_lowercase() == letter(index)).count()
}

pub(crate) fn starts_with(name: &str, index: u8) -> bool {
    name.chars().find(|c| c.is_alphanumeric()).is_some_and(|c| c.to_ascii_lowercase() == letter(index))
}

/// The names between them hold all twenty-six letters.
pub(crate) fn pangram<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let seen = names
        .flat_map(str::chars)
        .filter(char::is_ascii_alphabetic)
        .fold(0u32, |seen, c| seen | 1 << (c.to_ascii_lowercase() as u8 - b'a'));
    seen == (1 << 26) - 1
}

/// How many of the names begin with the letter most of them do.
pub(crate) fn most_with_one_initial<'a>(names: impl Iterator<Item = &'a str>) -> usize {
    let mut seen = [0usize; 26];
    for c in names.filter_map(|n| n.chars().find(|c| c.is_alphanumeric())).filter(char::is_ascii_alphabetic) {
        seen[usize::from(c.to_ascii_lowercase() as u8 - b'a')] += 1;
    }
    seen.into_iter().max().unwrap_or(0)
}

/// Two capitalized words of `name` begin with the same letter.
pub(crate) fn alliterative(name: &str) -> bool {
    let mut seen = 0u32;
    name.split(|c: char| c.is_whitespace() || c == '-').filter_map(|w| w.chars().find(|c| c.is_alphabetic())).any(|c| {
        if !c.is_ascii_uppercase() {
            return false;
        }
        let bit = 1 << (c as u8 - b'A');
        let again = seen & bit != 0;
        seen |= bit;
        again
    })
}

impl GameState {
    /// The name of the object `e` is now.
    pub(crate) fn entity_name(&self, e: super::EntityRef) -> Option<&'static str> {
        match e {
            super::EntityRef::Permanent(id) | super::EntityRef::Card(id) => self.find_card_anywhere(id).map(|c| c.definition.name),
            super::EntityRef::Player(_) => None,
        }
    }

    pub(crate) fn pick_letter_then(
        &mut self,
        among: &Selector,
        then: &Effect,
        initials: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let seat = ctx.controller;
        let names: Vec<&str> = self.resolve_selector(among, ctx).into_iter().filter_map(|e| self.entity_name(e)).collect();
        let score = |i: u8| -> usize {
            names.iter().map(|n| if initials { usize::from(starts_with(n, i)) } else { letters(n, i) }).sum()
        };
        // Most frequent first: a headless seat takes the first.
        let mut order: Vec<u8> = (1..=26).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(score(i)));
        let ballot = order.iter().map(|&i| letter(i).to_ascii_uppercase().to_string()).collect();
        let mut cursor = 0;
        let source = ctx.source.unwrap_or(CardId(0));
        let Some(pick) = self.ask_seat_option(&mut cursor, seat, "Choose a letter".into(), source, ballot, effect) else {
            return Ok(());
        };
        self.clear_answer_log();
        let body = Effect::BindScratch { scratch: ScratchBinding::LastDieRoll(order[pick]), body: Box::new(then.clone()) };
        self.run_effect(&body, ctx, events)
    }

    fn seat_statics(&self, seat: usize) -> impl Iterator<Item = &StaticEffect> {
        self.battlefield.iter().filter(move |c| c.controller == seat).flat_map(|c| self.live_statics(c).iter()).map(|sa| &sa.effect)
    }

    /// Squirrel-Powered Scheme: what each of `seat`'s die results is raised by.
    pub(crate) fn die_results_raised(&self, seat: usize) -> i32 {
        self.seat_statics(seat).map(|e| if let StaticEffect::YourDieResultsRaised(n) = e { i32::from(*n) } else { 0 }).sum()
    }

    /// Krark's Other Thumb.
    pub(crate) fn rolls_dice_twice(&self, seat: usize) -> bool {
        self.seat_statics(seat).any(|e| matches!(e, StaticEffect::YourDiceRolledTwice))
    }

    /// One die of a `RollDie`: rolled twice under the Thumb, with one of the two
    /// ignored; as two dice totalled after The Big Idea's second ability.
    pub(crate) fn roll_for_effect(&mut self, ctx: &EffectContext, sides: u8, twice: bool) -> u8 {
        let seat = ctx.controller;
        let one = |g: &mut Self| {
            let mut face = g.roll_one_die(seat, sides);
            if sides == 6 && face == 3 && g.seat_statics(seat).any(|e| matches!(e, StaticEffect::YouMayRerollThrees)) {
                // A headless seat takes the coin's edge: a reroll averages 3.5.
                let keep = g.person_picks_option(seat, ctx.source, "Reroll that 3?", 2, || vec!["Reroll".into(), "Keep it".into()]);
                if keep != Some(1) {
                    face = g.roll_one_die(seat, sides);
                    g.forget_rolls(seat, 1);
                }
            }
            if !twice {
                return face;
            }
            let other = g.roll_one_die(seat, sides);
            g.forget_rolls(seat, 1);
            let keep = g.person_picks_option(seat, ctx.source, "Keep which roll?", 2, || vec![face.to_string(), other.to_string()]);
            match keep {
                Some(0) => face,
                Some(_) => other,
                None => face.max(other),
            }
        };
        let first = one(self);
        if sides != 6 || self.players[seat].next_d6_is_two == 0 {
            return first;
        }
        self.players[seat].next_d6_is_two -= 1;
        first + one(self)
    }
}
