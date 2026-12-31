//! What to do next, and why: one instruction at a time, read off the table.
//!
//! The coach keeps no script. It looks at what the player sees and what they
//! are in the middle of, and says the next sensible thing, so a player who
//! does something else is simply advised from where that leaves them. What it
//! has explained once, it only names after that ([`Advice::key`]).

//!
//! This is what every lesson has: turns, creatures, attacks and blocks in a game
//! for two. What the later ones are about comes before it ([`super::answers`],
//! [`super::combat`]); Commander, with its three others, has its own
//! ([`super::commander`]).

use std::collections::HashSet;

use crabomination::card::{CardId, CardType, Keyword};
use crabomination::catalog::lookup_by_name;
use crabomination::game::{Target, TurnStep};
use crabomination::net::{ClientView, HandCardView, KnownCard, KnownStackItem, PermanentView, StackItemKind, StackItemView};

use super::Kind;
use crate::text::a_or_an;

/// What the player is asked to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Read, and press Next.
    Next,
    /// Click this card: to play it, aim at it, or send it into a fight.
    Card(CardId),
    /// Click this player: to aim at them, or to have a creature attack them.
    Player(usize),
    Pass,
    /// Confirm the attack.
    Attack,
    EndTurn,
    /// Answer the window that is open.
    Answer,
    /// Nothing: it is the Bot's move.
    Wait,
    /// Nothing more.
    Over,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Advice {
    /// What is being explained. The full words come once for each.
    pub key: &'static str,
    pub title: String,
    pub text: String,
    pub ask: Ask,
}

pub(super) fn advice(key: &'static str, title: impl Into<String>, text: impl Into<String>, ask: Ask) -> Advice {
    Advice { key, title: title.into(), text: text.into(), ask }
}

/// The [`Advice::key`] of a stop with nothing to do at it.
pub const NOTHING_TO_DO: &str = "pass";

/// What the player has begun and not sent, which only this client knows.
#[derive(Default, Clone, Debug)]
pub struct Hands {
    /// The card being aimed.
    pub aiming: Option<CardId>,
    /// Creatures picked to attack, and which player each goes for.
    pub attackers: Vec<(CardId, Option<usize>)>,
    /// The one of them that a click on a player sends there.
    pub sending: Option<CardId>,
    /// The creature picked to block, and the blocks made up so far.
    pub blocker: Option<CardId>,
    pub blocks: Vec<(CardId, CardId)>,
    pub blocks_in: bool,
    /// End Turn or Next Turn is passing for them.
    pub passing: bool,
}

/// The keys, as they are bound now.
pub struct Keys {
    pub pass: String,
    pub attack: String,
    pub end_turn: String,
}

/// What a player has learned by the end.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Topic {
    Lands,
    Creatures,
    Turns,
    Blocking,
    Spells,
    Attacking,
    Tricks,
    /// Mana kept for the other player's turn.
    Holding,
    Countering,
    /// A creature saved from a spell.
    Saving,
    /// Something done as the other player's turn ends.
    LastMoment,
    Flying,
    FirstStrike,
    /// Two creatures on one attacker.
    TwoOnOne,
    /// A trick for a fight, and one to get past the blockers.
    FightTrick,
    Over,
    Commander,
    /// It died, and is in the command zone again.
    Back,
    Again,
    CommanderDamage,
    /// Two players attacked at once.
    Split,
}

impl Topic {
    pub fn of(kind: Kind) -> &'static [Topic] {
        use Topic::*;
        match kind {
            Kind::First => &[Lands, Turns, Creatures, Blocking, Spells, Attacking, Tricks],
            Kind::Answers => &[Holding, Countering, LastMoment, Saving],
            Kind::Combat => &[Flying, FirstStrike, TwoOnOne, FightTrick, Over],
            Kind::Commander => &[Commander, Back, Again, CommanderDamage, Split],
        }
    }

    /// Whether the player is seen doing it.
    pub fn shown_by(self, cv: &ClientView) -> bool {
        let me = cv.your_seat;
        let my_turn = cv.active_player == me;
        let mut mine = cv.battlefield.iter().filter(|c| c.controller == me);
        let spells = || {
            cv.stack.iter().filter_map(|item| match item {
                StackItemView::Known(k) if k.kind == StackItemKind::Spell => Some(k),
                _ => None,
            })
        };
        let my_spells = || spells().filter(|k| k.controller == me);
        // A spell of theirs that is aimed at something, waiting to happen.
        let aimed = my_spells().any(|k| k.target.is_some());
        let at = |id: CardId| move |k: &KnownStackItem| k.target == Some(Target::Permanent(id));
        let fighting = cv.step == TurnStep::DeclareBlockers;
        let attacks = |c: &&PermanentView, keyword| c.attacking && c.keywords.contains(keyword);
        let casts = cv.players.get(me).and_then(|p| p.commander_casts.iter().map(|(_, n)| *n).max()).unwrap_or(0);
        let has = |c: &PermanentView| cv.players.get(me).is_some_and(|p| p.commanders.contains(&c.id));
        match self {
            Topic::Lands => mine.any(|c| c.card_types.contains(&CardType::Land)),
            Topic::Turns => cv.turn > 1,
            Topic::Creatures => mine.any(|c| c.is_creature()),
            Topic::Blocking => mine.any(|c| !c.blocking_attackers.is_empty()),
            Topic::Spells => aimed && !fighting,
            Topic::Attacking => mine.any(|c| c.attacking),
            Topic::Tricks => aimed && fighting,
            Topic::Holding => !my_turn && spells().any(|k| k.controller != me) && !cv.castable_hand.is_empty(),
            Topic::Countering => my_spells().any(|k| spells().any(|theirs| theirs.controller != me && at(theirs.source)(k))),
            Topic::Saving => {
                let mine: Vec<_> = mine.collect();
                let threatened = |k: &KnownStackItem| mine.iter().any(|c| at(c.id)(k));
                my_spells().any(threatened) && spells().any(|k| k.controller != me && threatened(k))
            }
            Topic::LastMoment => !my_turn && cv.step == TurnStep::End && my_spells().next().is_some(),
            Topic::Flying => mine.any(|c| attacks(&c, &Keyword::Flying)),
            Topic::FirstStrike => mine.any(|c| attacks(&c, &Keyword::FirstStrike) || !c.blocking_attackers.is_empty() && c.keywords.contains(&Keyword::FirstStrike)),
            Topic::TwoOnOne => {
                let blocked: Vec<_> = mine.filter_map(|c| c.blocking_attackers.first()).collect();
                blocked.iter().enumerate().any(|(i, at)| blocked[..i].contains(at))
            }
            Topic::FightTrick => aimed && fighting,
            Topic::Over => aimed && my_turn && cv.step == TurnStep::DeclareAttackers,
            Topic::Commander => mine.any(has),
            Topic::Back => cv.players.get(me).is_some_and(|p| !p.command.is_empty()) && casts >= 2,
            Topic::Again => casts >= 3,
            Topic::CommanderDamage => mine.any(|c| c.attacking && has(c)),
            Topic::Split => {
                let whom: Vec<_> = mine.filter_map(|c| c.attack_target).collect();
                whom.windows(2).any(|pair| pair[0] != pair[1])
            }
        }
    }
}

/// What the spells of the lessons' decks do.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Spell {
    Damage(i32),
    Pump(i32, i32),
    /// Counters a creature spell.
    Counter,
    /// Saves a creature from a spell.
    Save,
    /// A look at the top card, and a card.
    Draw,
    Kill,
}

pub(super) fn spell(name: &str) -> Option<Spell> {
    match name {
        "Shock" => Some(Spell::Damage(2)),
        "Lightning Bolt" => Some(Spell::Damage(3)),
        "Brute Strength" => Some(Spell::Pump(3, 1)),
        // And it flies.
        "Mighty Leap" => Some(Spell::Pump(2, 2)),
        "Essence Scatter" => Some(Spell::Counter),
        "Dive Down" => Some(Spell::Save),
        "Opt" => Some(Spell::Draw),
        "Murder" => Some(Spell::Kill),
        _ => None,
    }
}

pub(super) fn damage_of(name: &str) -> Option<i32> {
    if let Some(Spell::Damage(damage)) = spell(name) { Some(damage) } else { None }
}

/// How much more damage kills it.
pub(super) fn left(c: &PermanentView) -> i32 {
    c.toughness - c.damage as i32
}

pub(super) fn size(c: &PermanentView) -> String {
    format!("{}/{}", c.power, c.toughness)
}

/// "a", "a and b", for the names of creatures.
pub(super) fn names(creatures: &[&PermanentView]) -> String {
    let names: Vec<_> = creatures.iter().map(|c| c.name.as_str()).collect();
    crate::ui_kit::all_of(&names)
}

/// Whether `blocker` could block `attacker`, by flying, and be in the way.
pub(super) fn stands_in_the_way(blocker: &PermanentView, attacker: &PermanentView) -> bool {
    let has = |c: &PermanentView, keyword| c.keywords.contains(keyword);
    !blocker.tapped
        && (!has(attacker, &Keyword::Flying) || has(blocker, &Keyword::Flying) || has(blocker, &Keyword::Reach))
}

/// Whether `ours` lives through a fight with `theirs` alone.
pub(super) fn survives(ours: &PermanentView, theirs: &PermanentView) -> bool {
    let strikes_first = |a: &PermanentView, b: &PermanentView| {
        a.keywords.contains(&Keyword::FirstStrike) && !b.keywords.contains(&Keyword::FirstStrike)
    };
    left(ours) > theirs.power || (strikes_first(ours, theirs) && ours.power >= left(theirs))
}

/// The table as the coach reads it.
pub(super) struct Table<'a> {
    pub cv: &'a ClientView,
    pub hands: &'a Hands,
    pub keys: &'a Keys,
    pub done: &'a HashSet<&'static str>,
}

impl<'a> Table<'a> {
    pub fn new_to(&self, key: &'static str) -> bool {
        !self.done.contains(key)
    }

    pub fn me(&self) -> usize {
        self.cv.your_seat
    }

    /// The others who are still in it.
    pub fn foes(&self) -> impl Iterator<Item = usize> + use<'a> {
        let (cv, me) = (self.cv, self.me());
        cv.players.iter().filter(move |p| p.seat != me && !p.eliminated).map(|p| p.seat)
    }

    /// The other player; among more, whoever has the turn.
    pub fn bot(&self) -> usize {
        let turn = self.foes().find(|foe| *foe == self.cv.active_player);
        turn.or_else(|| self.foes().next()).unwrap_or(1 - self.me().min(1))
    }

    /// "the Bot", or "the Red Bot".
    pub fn the(&self, seat: usize) -> String {
        self.cv.players.get(seat).map_or("someone".into(), |p| format!("the {}", p.name))
    }

    pub fn bots_life(&self) -> i32 {
        self.cv.players[self.bot()].life
    }

    pub fn creatures(&self, seat: usize) -> impl Iterator<Item = &'a PermanentView> + use<'a> {
        self.cv.battlefield.iter().filter(move |c| c.controller == seat && c.is_creature())
    }

    /// Cards in hand that could be played now.
    pub fn playable(&self) -> impl Iterator<Item = &'a KnownCard> + use<'a> {
        let cv = self.cv;
        cv.players[cv.your_seat].hand.iter().filter_map(move |h| match h {
            HandCardView::Known(k) if cv.castable_hand.contains(&k.id) => Some(k),
            _ => None,
        })
    }

    pub fn in_hand(&self, id: CardId) -> Option<&'a KnownCard> {
        self.cv.players[self.me()].hand.iter().find_map(|h| match h {
            HandCardView::Known(k) if k.id == id => Some(k),
            _ => None,
        })
    }

    /// The cards in hand that can be read.
    pub fn hand(&self) -> impl Iterator<Item = &'a KnownCard> + use<'a> {
        self.cv.players[self.cv.your_seat].hand.iter().filter_map(|h| match h {
            HandCardView::Known(k) => Some(k),
            _ => None,
        })
    }

    /// A card in hand that could be played now and does this.
    pub fn have(&self, what: Spell) -> Option<&'a KnownCard> {
        self.playable().find(|card| spell(&card.name) == Some(what))
    }

    /// My lands that can still make mana.
    pub fn mana(&self) -> usize {
        let mine = self.cv.battlefield.iter().filter(|c| c.controller == self.me() && !c.tapped);
        mine.filter(|c| c.card_types.contains(&CardType::Land)).count()
    }

    /// The other player's spell on top of the stack.
    pub fn their_spell(&self) -> Option<&'a KnownStackItem> {
        match self.cv.stack.last()? {
            StackItemView::Known(k) if k.controller != self.me() && k.kind == StackItemKind::Spell => Some(k),
            _ => None,
        }
    }

    /// My creature that this is aimed at.
    pub fn mine_under(&self, spell: &KnownStackItem) -> Option<&'a PermanentView> {
        let Some(Target::Permanent(id)) = spell.target else { return None };
        self.creatures(self.me()).find(|c| c.id == id)
    }

    /// What `damage` is best spent on: a creature it kills, or the Bot when it
    /// ends the game.
    fn worth_burning(&self, damage: i32) -> Option<Option<&'a PermanentView>> {
        if self.bots_life() <= damage {
            return Some(None);
        }
        let kills = self.creatures(self.bot()).filter(|c| left(c) <= damage);
        kills.max_by_key(|c| c.power).map(Some)
    }

    /// The Bot's creature in the way of one of ours, and ours, where a pump
    /// turns a fight that isn't won into one that is.
    fn worth_pumping(&self, (power, toughness): (i32, i32)) -> Option<(&'a PermanentView, &'a PermanentView)> {
        self.creatures(self.bot())
            .filter_map(|blocker| {
                let id = blocker.blocking_attackers.first()?;
                let ours = self.creatures(self.me()).find(|c| c.id == *id)?;
                let wins = |p: i32, t: i32| ours.power + p >= left(blocker) && left(ours) + t > blocker.power;
                (!wins(0, 0) && wins(power, toughness)).then_some((blocker, ours))
            })
            .max_by_key(|(blocker, _)| blocker.power)
    }

    /// Who should attack: everyone when that wins, and else those that live
    /// through any block.
    pub fn attackers(&self) -> Vec<&'a PermanentView> {
        let ready: Vec<_> = self
            .creatures(self.me())
            .filter(|c| !c.tapped && !c.attacking && (!c.summoning_sick || c.keywords.contains(&Keyword::Haste)))
            .collect();
        let blockers: Vec<_> = self.creatures(self.bot()).filter(|c| !c.tapped).collect();
        let mut hits: Vec<_> = ready.iter().map(|c| c.power).collect();
        hits.sort_unstable_by_key(|power| std::cmp::Reverse(*power));
        let gets_through: i32 = hits.iter().skip(blockers.len()).sum();
        if gets_through >= self.bots_life() {
            return ready;
        }
        let safe = |c: &&PermanentView| blockers.iter().all(|b| !stands_in_the_way(b, c) || survives(c, b));
        ready.into_iter().filter(|c| c.power > 0 && safe(c)).collect()
    }

    /// The pass button, by what it says now.
    pub fn pass(&self) -> String {
        let blocks = (!self.hands.blocks_in).then_some(&self.hands.blocks[..]);
        format!("{} ({})", crate::systems::game_ui::pass_does(self.cv, blocks), self.keys.pass)
    }

    pub fn end_turn(&self) -> String {
        format!("End Turn ({})", self.keys.end_turn)
    }
}

/// The next thing to tell the player. `done` holds the [`Advice::key`]s they
/// have been through.
pub fn advise(kind: Kind, cv: &ClientView, hands: &Hands, keys: &Keys, done: &HashSet<&'static str>) -> Advice {
    let t = Table { cv, hands, keys, done };
    if cv.game_over.is_some() {
        return advice("over", "", "", Ask::Over);
    }
    let own = match kind {
        Kind::First => None,
        Kind::Answers => super::answers::advise(&t),
        Kind::Combat => super::combat::advise(&t),
        Kind::Commander => super::commander::advise(&t),
    };
    own.unwrap_or_else(|| basics(&t))
}

fn basics(t: &Table) -> Advice {
    let (cv, hands, me) = (t.cv, t.hands, t.me());
    let my_turn = cv.active_player == me;
    if let Some(asked) = &cv.pending_decision {
        return if asked.acting_player == me {
            advice("answer", "Your choice", "The game asks you something. Answer it in the window to go on.", Ask::Answer)
        } else {
            wait(t)
        };
    }
    if let Some(card) = hands.aiming.and_then(|id| t.in_hand(id)) {
        return aim(t, card);
    }
    if cv.priority != me {
        return wait(t);
    }
    if let Some(item) = cv.stack.last() {
        return on_the_stack(t, item);
    }
    match cv.step {
        TurnStep::PreCombatMain | TurnStep::PostCombatMain if my_turn && !hands.passing => main_phase(t),
        TurnStep::DeclareAttackers if my_turn && !hands.passing => attack(t),
        TurnStep::DeclareBlockers if my_turn => blocked(t),
        _ if my_turn && hands.passing => wait(t),
        TurnStep::DeclareAttackers if t.creatures(t.bot()).any(|c| c.attacking) => attacked(t),
        TurnStep::DeclareBlockers if cv.declares_blocks(me) && !hands.blocks_in => block(t),
        _ => nothing_to_do(t),
    }
}

pub(super) fn nothing_to_do(t: &Table) -> Advice {
    advice(NOTHING_TO_DO, "Go on", format!("There is nothing you need to do here. Press {}.", t.pass()), Ask::Pass)
}

/// The Bot has the move.
pub(super) fn wait(t: &Table) -> Advice {
    if t.cv.active_player == t.me() {
        return advice("bot-answers", "One moment", "The Bot decides if it has an answer.", Ask::Wait);
    }
    let text = if t.new_to("bots-turn") {
        "The Bot does what you just did: it plays a land, and then what its lands can pay for."
    } else {
        "See what it plays."
    };
    advice("bots-turn", "The Bot's turn", text, Ask::Wait)
}

/// A main phase: a land, a spell that clears the way, the attack, and then
/// creatures with the mana that is left.
fn main_phase(t: &Table) -> Advice {
    let begun = t.cv.battlefield.iter().any(|c| c.controller == t.me());
    if !begun && t.cv.turn == 1 {
        if t.new_to("welcome") {
            let text = format!(
                "You have {} life and the Bot, across the table, has {}. Bring it down to 0 and you win.\n\n\
                 This is a real game with real rules, only shorter than most.",
                t.cv.players[t.me()].life,
                t.bots_life(),
            );
            return advice("welcome", "Welcome", text, Ask::Next);
        }
        if t.new_to("hand") {
            let text = "The cards along the bottom are your hand. Point at one to read it, and hold Alt to see it \
                        large.\n\nA green frame means that you can play the card right now.";
            return advice("hand", "Your hand", text, Ask::Next);
        }
    }
    if let Some(land) = play_a_land(t) {
        return land;
    }
    for card in t.playable() {
        if let Some(Spell::Damage(damage)) = spell(&card.name)
            && let Some(at) = t.worth_burning(damage)
        {
            return burn(t, card, damage, at);
        }
    }
    let attackers = t.attackers();
    if t.cv.step == TurnStep::PreCombatMain && !attackers.is_empty() {
        return go_to_combat(t, &attackers);
    }
    match best_creature(t, |_| true) {
        Some(creature) => cast(t, creature),
        None => end_turn(t),
    }
}

/// The biggest creature to cast of those that will do.
pub(super) fn best_creature<'a>(t: &Table<'a>, will_do: impl Fn(&KnownCard) -> bool) -> Option<&'a KnownCard> {
    t.playable().filter(|c| c.card_types.contains(&CardType::Creature) && will_do(c)).min_by_key(|c| {
        let size = lookup_by_name(&c.name).map_or(0, |d| d.power + d.toughness);
        std::cmp::Reverse((c.cost.cmc(), size))
    })
}

/// The turn's land, if there is one to play.
pub(super) fn play_a_land(t: &Table) -> Option<Advice> {
    let land = t.playable().find(|c| c.card_types.contains(&CardType::Land))?;
    let name = &land.name;
    let ask = Ask::Card(land.id);
    Some(if t.new_to("land") {
        let text = format!(
            "Lands make mana, which pays for all your other cards. You can play one land each turn.\n\n\
             Click {} {name}.",
            a_or_an(name)
        );
        advice("land", "Play a land", text, ask)
    } else if t.new_to("new-turn") {
        let text = format!(
            "At the start of your turn the cards you have used turn upright again, ready for use, and you draw \
             a new one.\n\nBegin with a land: click {} {name}.",
            a_or_an(name)
        );
        advice("new-turn", "Your turn again", text, ask)
    } else {
        advice("next-land", "Play a land", format!("Your one land for this turn: click {} {name}.", a_or_an(name)), ask)
    })
}

pub(super) fn cast(t: &Table, card: &KnownCard) -> Advice {
    let (name, cost) = (&card.name, card.cost.cmc());
    let ask = Ask::Card(card.id);
    if t.new_to("cast") {
        let text = format!(
            "The top right corner of a card shows what it costs. {name} costs {cost}, and your lands can pay \
             that.\n\nClick {name}. The game taps the lands for you."
        );
        return advice("cast", "Cast a creature", text, ask);
    }
    let after_combat = t.cv.step == TurnStep::PostCombatMain;
    if after_combat && t.new_to("cast-after") {
        let text = format!(
            "You have mana left. After combat is a good time to spend it, since until then the Bot has to guess \
             what you will play.\n\nClick {name}."
        );
        return advice("cast-after", "After combat", text, ask);
    }
    advice("cast-more", "Cast a creature", format!("You can pay for {name}. Click it."), ask)
}

pub(super) fn end_turn(t: &Table) -> Advice {
    let button = t.end_turn();
    let arrived = t.creatures(t.me()).find(|c| c.summoning_sick && !c.tapped);
    match arrived {
        Some(c) if t.new_to("end-arrived") => {
            let text = format!(
                "{name} is {size}: it deals {power} damage, and {toughness} damage in one turn kills it.\n\n\
                 A creature can't attack on the turn it arrives, so that is all for now. Press {button}.",
                name = c.name,
                size = size(c),
                power = c.power,
                toughness = c.toughness,
            );
            advice("end-arrived", "End your turn", text, Ask::EndTurn)
        }
        None if t.new_to("end-first") && t.cv.turn == 1 => {
            let text = format!(
                "The top right corner of a card shows what it costs. Everything else in your hand costs more than \
                 the one mana you have.\n\nSo that is your turn. Press {button}."
            );
            advice("end-first", "End your turn", text, Ask::EndTurn)
        }
        _ => advice("end", "End your turn", format!("That is all for this turn. Press {button}."), Ask::EndTurn),
    }
}

// ── Spells ───────────────────────────────────────────────────────────────────

fn burn(t: &Table, card: &KnownCard, damage: i32, at: Option<&PermanentView>) -> Advice {
    let name = &card.name;
    let ask = Ask::Card(card.id);
    let Some(at) = at else {
        let text = format!("{name} deals {damage} damage, and the Bot has {} life. Click {name}.", t.bots_life());
        return advice("burn-bot", "Win the game", text, ask);
    };
    if t.new_to("burn") {
        let text = format!(
            "The Bot's {theirs} could block your attack. {name} deals {damage} damage to anything you like, \
             which is enough to kill it.\n\nClick {name}, and then {theirs}.",
            theirs = at.name,
        );
        return advice("burn", "Aim a spell", text, ask);
    }
    advice("burn-more", "Clear the way", format!("{name} kills the Bot's {}. Click {name}.", at.name), ask)
}

/// A card has been clicked that wants a target.
fn aim(t: &Table, card: &KnownCard) -> Advice {
    let at = match spell(&card.name) {
        Some(Spell::Damage(damage)) => t.worth_burning(damage),
        Some(Spell::Pump(power, toughness)) => t.worth_pumping((power, toughness)).map(|(_, ours)| Some(ours)),
        _ => None,
    };
    match at {
        Some(Some(at)) => aim_at(&card.name, &at.name, at.id),
        Some(None) => {
            let text = "Now click the Bot itself: its panel at the top right.";
            advice("aim", format!("Aim {}", card.name), text, Ask::Player(t.bot()))
        }
        None => keep_it(card),
    }
}

/// Now for the target.
pub(super) fn aim_at(card: &str, whom: &str, id: CardId) -> Advice {
    advice("aim", format!("Aim {card}"), format!("Now click {whom}."), Ask::Card(id))
}

/// A card is being aimed that has nothing to do yet.
pub(super) fn keep_it(card: &KnownCard) -> Advice {
    let text = "Nothing on the table is worth it yet. Press Esc to keep the card for later.";
    advice("aim-nothing", format!("Aim {}", card.name), text, Ask::Wait)
}

/// Something has been cast and not happened yet.
pub(super) fn on_the_stack(t: &Table, item: &StackItemView) -> Advice {
    let (name, mine) = match item {
        StackItemView::Known(k) => (k.name.as_str(), k.controller == t.me()),
        StackItemView::Hidden { controller, .. } => ("a card", *controller == t.me()),
    };
    let pass = t.pass();
    if mine {
        if t.new_to("my-spell") {
            let text = format!(
                "A card doesn't happen at once. It waits on the stack first, so that the other player can answer \
                 it.\n\nPress {pass}. The Bot has no answer, and {name} goes through."
            );
            return advice("my-spell", "On the stack", text, Ask::Pass);
        }
        return advice("my-spells", name, format!("Press {pass} to let it happen."), Ask::Pass);
    }
    let title = format!("The Bot casts {name}");
    if t.new_to("bots-spell") {
        let text = format!(
            "It waits on the stack until you have had your chance to answer it. Only instants can do that, and \
             you hold none.\n\nPress {pass} to let it happen."
        );
        return advice("bots-spell", title, text, Ask::Pass);
    }
    if t.done.contains("block-confirm") && t.new_to("after-block") && t.creatures(t.me()).next().is_some() {
        let text = format!(
            "The damage your creature took in that fight wears off at the end of the turn.\n\n\
             Now the Bot spends its mana. Press {pass} to let it."
        );
        return advice("after-block", title, text, Ask::Pass);
    }
    advice("bots-spells", title, format!("Press {pass} to let it happen."), Ask::Pass)
}

// ── Attacking ────────────────────────────────────────────────────────────────

pub(super) fn go_to_combat(t: &Table, attackers: &[&PermanentView]) -> Advice {
    let pass = t.pass();
    let who = names(attackers);
    let hits: i32 = attackers.iter().map(|c| c.power).sum();
    let blockers: Vec<_> = t.creatures(t.bot()).filter(|c| !c.tapped).collect();
    if blockers.is_empty() && hits >= t.bots_life() {
        let text = format!(
            "The Bot has {} life and nobody to block, and your creatures deal {hits}. Attack with everything!\n\n\
             Press {pass} to go to combat.",
            t.bots_life(),
        );
        return advice("to-win", "This is the win", text, Ask::Pass);
    }
    if t.new_to("to-combat") {
        let why = match blockers.as_slice() {
            [] => format!("The Bot has nobody to block, and {who} has been here since last turn, so it can attack."),
            _ => format!("{who} can attack: nothing the Bot has would kill it."),
        };
        let text = format!(
            "{why}\n\nCombat comes after your first main phase. The chart on the left shows where the turn is. \
             Press {pass} to go on."
        );
        return advice("to-combat", "Time to attack", text, Ask::Pass);
    }
    let why = match blockers.as_slice() {
        [] => "The Bot has nobody to block.".to_string(),
        [one] => format!(
            "The Bot's {} deals only {} damage, so whichever of yours it blocks lives through it.",
            one.name, one.power
        ),
        _ => "Nothing the Bot has would kill what you attack with.".to_string(),
    };
    advice("to-combat-again", "Attack", format!("{why} Press {pass} to go to combat."), Ask::Pass)
}

/// Picking who attacks, and sending them.
pub(super) fn attack(t: &Table) -> Advice {
    attack_with(t, t.attackers())
}

pub(super) fn attack_with(t: &Table, who: Vec<&PermanentView>) -> Advice {
    if t.creatures(t.me()).any(|c| c.attacking) {
        let text = format!("Your attack is on its way. Press {} to see if the Bot blocks.", t.pass());
        return advice("attack-sent", "Attack", text, Ask::Pass);
    }
    let send: Vec<_> = who.into_iter().filter(|c| t.cv.legal_attackers.contains(&c.id)).collect();
    let picked = &t.hands.attackers;
    let key = &t.keys.attack;
    if send.is_empty() && picked.is_empty() {
        let text = format!("None of your creatures should attack this turn. Press {}.", t.pass());
        return advice("no-attack", "Stay home", text, Ask::Pass);
    }
    let missing = send.iter().find(|c| !picked.iter().any(|(id, _)| *id == c.id));
    let extra = picked.iter().any(|(id, _)| !send.iter().any(|c| c.id == *id));
    match missing {
        // With nobody picked, the button sends everyone who can.
        Some(_) if picked.is_empty() && !t.new_to("attack-confirm") && send.len() == t.cv.legal_attackers.len() => {
            advice("attack-all", "Attack", format!("Everyone goes: press Attack All ({key})."), Ask::Attack)
        }
        Some(c) if t.new_to("attack-pick") => {
            let text = format!("Click {}. An arrow shows whom it attacks.", c.name);
            advice("attack-pick", "Choose who attacks", text, Ask::Card(c.id))
        }
        Some(c) if !extra => {
            let text = format!("Click {}{}.", c.name, if picked.is_empty() { "" } else { " as well" });
            advice("attack-more", "Choose who attacks", text, Ask::Card(c.id))
        }
        _ => {
            let text = if t.new_to("attack-confirm") {
                format!(
                    "Attacking taps a creature, so it can't block on the Bot's next turn.\n\n\
                     Press Confirm Attack ({key})."
                )
            } else {
                format!("Press Confirm Attack ({key}).")
            };
            advice("attack-confirm", "Send them", text, Ask::Attack)
        }
    }
}

/// Your attack, with the Bot's blocks in and no damage dealt yet.
pub(super) fn blocked(t: &Table) -> Advice {
    let pass = t.pass();
    for card in t.playable() {
        let Some(Spell::Pump(power, toughness)) = spell(&card.name) else { continue };
        let Some((blocker, ours)) = t.worth_pumping((power, toughness)) else { continue };
        let (name, mine, theirs) = (&card.name, &ours.name, &blocker.name);
        let becomes = format!("{}/{}", ours.power + power, ours.toughness + toughness);
        let text = if t.new_to("trick") {
            format!(
                "{theirs} ({}) blocks {mine}, and {mine} doesn't hit hard enough to kill it.\n\n\
                 {name} is an instant, which you can cast even now. It makes {mine} {becomes} for this turn. \
                 Click {name}, and then {mine}.",
                size(blocker),
            )
        } else {
            format!("{name} makes {mine} {becomes}, which beats {theirs}. Click {name}.")
        };
        return advice("trick", "Win the fight", text, Ask::Card(card.id));
    }
    let blocks: Vec<_> = t.creatures(t.bot()).filter(|c| !c.blocking_attackers.is_empty()).collect();
    let text = match blocks.as_slice() {
        [] => format!("The Bot doesn't block, so your attack hits it. Press {pass} to deal the damage."),
        blocks => format!(
            "{} blocks. A creature that is blocked fights the one in its way, and the others hit the Bot. \
             Press {pass} to deal the damage.",
            names(blocks),
        ),
    };
    advice("damage", "Damage", text, Ask::Pass)
}

// ── Blocking ─────────────────────────────────────────────────────────────────

/// The Bot attacks; blocks come next.
pub(super) fn attacked(t: &Table) -> Advice {
    let attackers: Vec<_> = t.creatures(t.bot()).filter(|c| c.attacking).collect();
    let hits: i32 = attackers.iter().map(|c| c.power).sum();
    let pass = t.pass();
    let title = "The Bot attacks";
    let whom = names(&attackers);
    if !t.creatures(t.me()).any(|c| !c.tapped) {
        let text = format!(
            "{whom} would deal you {hits} damage, and you have no creature that could block. Press {pass} to go on."
        );
        return advice("attacked-open", title, text, Ask::Pass);
    }
    match attackers.as_slice() {
        [c] if t.new_to("attacked") => {
            let text = format!(
                "{whom} comes at you. It is {size}, so it costs you {hits} life unless one of your creatures \
                 blocks it.\n\nPress {pass} to go on to your blocks.",
                size = size(c),
            );
            advice("attacked", title, text, Ask::Pass)
        }
        _ => {
            let text = format!("{whom} would deal you {hits} damage. Press {pass} to go on to your blocks.");
            advice("attacked-again", title, text, Ask::Pass)
        }
    }
}

/// The next block worth making: ours, that lives through it, and theirs.
pub(super) fn next_block<'a>(t: &Table<'a>) -> Option<(&'a PermanentView, &'a PermanentView)> {
    let made = &t.hands.blocks;
    let mut open: Vec<_> =
        t.creatures(t.bot()).filter(|c| c.attacking && !made.iter().any(|(_, a)| *a == c.id)).collect();
    open.sort_by_key(|c| std::cmp::Reverse(c.power));
    open.into_iter().find_map(|theirs| {
        t.creatures(t.me())
            .filter(|c| !c.tapped && !made.iter().any(|(b, _)| *b == c.id))
            .filter(|c| survives(c, theirs) && t.cv.block_is_legal(c.id, theirs.id))
            // One that kills it, if there is one, and the smallest that will do.
            .min_by_key(|c| (c.power < left(theirs), c.power + c.toughness))
            .map(|ours| (ours, theirs))
    })
}

pub(super) fn block(t: &Table) -> Advice {
    let pass = t.pass();
    if let Some(picked) = t.hands.blocker.and_then(|id| t.creatures(t.me()).find(|c| c.id == id)) {
        let theirs = next_block(t).filter(|(ours, _)| ours.id == picked.id).map(|(_, theirs)| theirs).or_else(|| {
            t.creatures(t.bot()).find(|c| c.attacking && t.cv.block_is_legal(picked.id, c.id))
        });
        if let Some(theirs) = theirs {
            return advice("block-whom", "Block", format!("Now click {}.", theirs.name), Ask::Card(theirs.id));
        }
    }
    if let Some((ours, theirs)) = next_block(t) {
        let (mine, other) = (&ours.name, &theirs.name);
        let kills = ours.power >= left(theirs);
        let result = if kills { "Yours wins that fight and lives" } else { "Yours lives through that fight" };
        let text = if t.new_to("block") {
            format!(
                "Your {mine} is {} and {other} is {}. {result}, and you lose no life.\n\n\
                 Click your {mine}, and then {other}.",
                size(ours),
                size(theirs),
            )
        } else {
            format!("Your {mine} can block {other} and live. Click your {mine}.")
        };
        return advice("block", "Block it", text, Ask::Card(ours.id));
    }
    if t.hands.blocks.is_empty() {
        let text = format!("You have no block that your creature would live through. Press {pass} to take the damage.");
        return advice("no-block", "No good block", text, Ask::Pass);
    }
    advice("block-confirm", "Block", format!("Press {pass} to confirm the block."), Ask::Pass)
}

/// What a click on `ask` aims at, for a spell being aimed.
#[cfg(test)]
pub fn target_of(ask: Ask) -> Option<Target> {
    match ask {
        Ask::Card(id) => Some(Target::Permanent(id)),
        Ask::Player(seat) => Some(Target::Player(seat)),
        _ => None,
    }
}
