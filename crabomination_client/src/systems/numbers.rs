//! Your numbers: what the kept games (`systems::match_history`) say about each deck. How
//! often it wins, going first and second, against which colors and decks, and with which
//! cards drawn. A page of the History panel.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use crabomination::characters;
use crabomination::deck_test::Won;
use crabomination::net::{ClientView, DecisionWire, HandCardView};

use super::match_history::{MatchHistory, MatchRecord};
use crate::mana_text::mana_text;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Pick, body, column, count, heading, note, percent, pick, row, share_bar, text};

/// A card, or a deck across the table, is told about from so many games on.
const TELLING: u32 = 3;
/// How many decks there are buttons for, and how many rows each list has.
const DECKS: usize = 6;
const ROWS: usize = 8;

// ── What a game leaves behind ────────────────────────────────────────────────

/// The cards the player has drawn in the game that is on.
#[derive(Resource, Default)]
pub struct Drawn(BTreeSet<String>);

/// Follow the hand, and what comes from it.
pub fn follow_hand(view: Res<crate::net_plugin::CurrentView>, mut drawn: ResMut<Drawn>, mut turn: Local<u32>) {
    if !view.is_changed() {
        return;
    }
    let Some(cv) = view.0.as_ref().filter(|cv| !cv.read_only) else { return };
    if cv.turn < *turn {
        drawn.0.clear();
    }
    *turn = cv.turn;
    // The hands that were sent back were never played with.
    let choosing = cv.pending_decision.as_ref().and_then(|p| p.decision.as_ref());
    if matches!(choosing, Some(DecisionWire::Mulligan { .. })) {
        drawn.0.clear();
        return;
    }
    let Some(me) = cv.players.iter().find(|p| p.seat == cv.your_seat) else { return };
    let hand = me.hand.iter().filter_map(|card| match card {
        HandCardView::Known(card) => Some(&card.name),
        HandCardView::Hidden { .. } => None,
    });
    let board = cv.battlefield.iter().filter(|c| c.owner == cv.your_seat && !c.is_token && !me.commanders.contains(&c.id)).map(|c| &c.name);
    for name in hand.chain(board) {
        if !drawn.0.contains(name) {
            drawn.0.insert(name.clone());
        }
    }
}

impl Drawn {
    /// Those that say something about a deck: its lands don't.
    pub(super) fn spells(&self) -> Vec<String> {
        let spell = |name: &&String| {
            crabomination::catalog::lookup_arc_by_name(name).is_some_and(|card| !card.is_land())
        };
        self.0.iter().filter(spell).cloned().collect()
    }
}

/// What a card says about the colors of its deck. A land for all of them says nothing.
fn says(card: &crabomination::card::CardDefinition) -> crabomination::mana::ColorSet {
    if !card.is_land() {
        return card.printed_color_set();
    }
    let makes = crabomination::server::bot::land_color_output(card);
    if makes.len() > 3 { crabomination::mana::ColorSet::empty() } else { makes }
}

/// The colors each opponent's cards had, as far as they were seen: "WU".
pub(super) fn colors_against(cv: &ClientView) -> Vec<String> {
    let theirs = cv.players.iter().filter(|p| !cv.same_team(p.seat, cv.your_seat));
    let of = |p: &crabomination::net::PlayerView| {
        let board = cv.battlefield.iter().filter(|c| c.owner == p.seat && !c.is_token).map(|c| &c.name);
        let command = p.command.iter().filter_map(|card| match card {
            HandCardView::Known(card) => Some(&card.name),
            HandCardView::Hidden { .. } => None,
        });
        let mut colors = crabomination::mana::ColorSet::empty();
        for name in board.chain(command).chain(p.graveyard.iter().map(|c| &c.name)) {
            if let Some(card) = crabomination::catalog::lookup_arc_by_name(name) {
                colors = colors.union(says(&card));
            }
        }
        letters(colors)
    };
    theirs.map(of).collect()
}

const COLORS: [(char, &str); 5] = [('W', "White"), ('U', "Blue"), ('B', "Black"), ('R', "Red"), ('G', "Green")];

fn letters(colors: crabomination::mana::ColorSet) -> String {
    crabomination::mana::Color::ALL.into_iter().zip(COLORS).filter(|(c, _)| colors.contains(*c)).map(|(_, (l, _))| l).collect()
}

/// What is across the table: the deck a bot is named for ("Marn: Sigarda (GW)"), or who.
fn across(name: &str) -> &str {
    let bot = characters::by_label(name).is_some() || name.starts_with("Bot");
    match name.split_once(": ") {
        Some((_, deck)) if bot => deck,
        _ => name,
    }
}

// ── What they add up to ──────────────────────────────────────────────────────

/// The games of one deck, or of all.
#[derive(Debug, Clone, Default, PartialEq)]
struct Numbers {
    all: Won,
    first: Won,
    second: Won,
    turns: u32,
    /// The wins there would be if everyone at each table were as good.
    fair: f64,
    /// Against each color, in their order, as far as it was seen.
    colors: [Won; 5],
    /// Against each deck or player, the most played first.
    against: Vec<(String, Won)>,
    /// With each card drawn, the best first.
    cards: Vec<(String, Won)>,
}

impl Numbers {
    fn of<'a>(games: impl Iterator<Item = &'a MatchRecord>) -> Self {
        let mut it = Numbers::default();
        let (mut against, mut cards) = (BTreeMap::<&str, Won>::new(), BTreeMap::<&str, Won>::new());
        for game in games {
            let won = game.won == Some(true);
            it.all.add(won);
            it.turns += game.turns;
            it.fair += 1.0 / f64::from(game.place.map_or(2, |(_, of)| of.max(2)));
            match game.first {
                Some(true) => it.first.add(won),
                Some(false) => it.second.add(won),
                None => {}
            }
            for (color, record) in COLORS.iter().zip(&mut it.colors) {
                if game.against.iter().any(|seen| seen.contains(color.0)) {
                    record.add(won);
                }
            }
            for name in game.opponents.iter().map(|name| across(name)).collect::<BTreeSet<_>>() {
                against.entry(name).or_default().add(won);
            }
            for name in &game.drawn {
                cards.entry(name).or_default().add(won);
            }
        }
        let told = |all: BTreeMap<&str, Won>| {
            let enough = |(name, won): (&str, Won)| (won.of >= TELLING).then(|| (name.to_string(), won));
            all.into_iter().filter_map(enough).collect::<Vec<_>>()
        };
        (it.against, it.cards) = (told(against), told(cards));
        it.against.sort_by_key(|(_, won)| std::cmp::Reverse(won.of));
        // Two wins of three say less than eight of twelve.
        let sure = |won: &Won| crabomination::recommend::wilson(won.won, won.of, 1.0).0;
        it.cards.sort_by(|a, b| sure(&b.1).total_cmp(&sure(&a.1)).then(b.1.of.cmp(&a.1.of)));
        it
    }

    /// The share of wins that would be fair at such tables.
    fn even(&self) -> f64 {
        self.fair / f64::from(self.all.of.max(1))
    }
}

// ── The page ─────────────────────────────────────────────────────────────────

/// The deck it is about, by its name and format, or all.
#[derive(Resource, Default, Clone, PartialEq, Eq)]
pub struct About(Option<(String, String)>);

#[derive(Component)]
pub struct Tell(Option<(String, String)>);

pub fn choose(pressed: Query<(&Interaction, &Tell), Changed<Interaction>>, mut about: ResMut<About>) {
    if let Some((_, tell)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) {
        about.set_if_neq(About(tell.0.clone()));
    }
}

/// The decks to choose from, outside of what scrolls.
pub(super) fn decks(p: &mut ChildSpawnerCommands, f: &UiFonts, history: &MatchHistory, about: &About) {
    let decks = history.by_deck();
    if decks.is_empty() {
        return;
    }
    let wrap = Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), flex_shrink: 0.0, ..row(6.0) };
    p.spawn(wrap).with_children(|r| {
        pick(r, f, "All Games", None, Tell(None)).insert(Pick(about.0.is_none()));
        for ((name, format), _) in decks.into_iter().take(DECKS) {
            let it = Some((name.clone(), format));
            pick(r, f, &name, None, Tell(it.clone())).insert(Pick(about.0 == it));
        }
    });
}

pub(super) fn page(p: &mut ChildSpawnerCommands, f: &UiFonts, history: &MatchHistory, about: &About) {
    let is_it = |m: &&MatchRecord| match &about.0 {
        Some((name, format)) => m.deck == *name && m.format == *format,
        None => true,
    };
    let it = Numbers::of(history.0.iter().filter(is_it));
    if it.all.of == 0 {
        p.spawn(body(f, "Finish a game, and it is counted here."));
        return;
    }
    let even = it.even();
    p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(8.0), flex_shrink: 0.0, ..row(28.0) }).with_children(|r| {
        let mut tile = |what: &str, value: String, about: String| {
            r.spawn(column(0.0)).with_children(|c| {
                c.spawn(note(f, what));
                c.spawn(text(f, value, 24.0, theme::TEXT_PRIMARY));
                c.spawn(note(f, about));
            });
        };
        let share = |won: Won| if won.of == 0 { "–".to_string() } else { percent(won.share()) };
        tile("Won", share(it.all), format!("{} of {}", it.all.won, count(it.all.of as usize, "game")));
        tile("Going first", share(it.first), format!("{} of {}", it.first.won, it.first.of));
        tile("Going second", share(it.second), format!("{} of {}", it.second.won, it.second.of));
        let turns = f64::from(it.turns) / f64::from(it.all.of);
        tile("A game takes", format!("{turns:.0}"), "turns, everyone's together".into());
    });
    if it.colors.iter().any(|won| won.of > 0) {
        head(p, f, "Against each color");
        for ((letter, name), won) in COLORS.into_iter().zip(it.colors) {
            line(p, f, Some(letter), name, won, even);
        }
    }
    if !it.against.is_empty() {
        head(p, f, "Against the decks and players you met most");
        for (name, won) in it.against.iter().take(ROWS) {
            line(p, f, None, name, *won, even);
        }
    }
    head(p, f, "When you drew these cards");
    if it.cards.is_empty() {
        p.spawn(body(f, format!("Cards are listed once you drew them in {}.", count(TELLING as usize, "game"))));
        return;
    }
    p.spawn(note(f, "A card can be high because its deck is. Compare it with others of the same deck."));
    let best = it.cards.len().min(ROWS);
    // The other end of the list, if it is another.
    let worst = it.cards.len().saturating_sub(ROWS / 2).max(best);
    for (name, won) in &it.cards[..best] {
        line(p, f, None, name, *won, even);
    }
    if worst < it.cards.len() {
        head(p, f, "And these won least");
        for (name, won) in it.cards[worst..].iter().rev() {
            line(p, f, None, name, *won, even);
        }
    }
}

fn head(p: &mut ChildSpawnerCommands, f: &UiFonts, what: &str) {
    p.spawn((heading(f, what, 16.0), Node { margin: UiRect::top(Val::Px(6.0)), flex_shrink: 0.0, ..default() }));
}

/// "● Red  ▬▬▬▬  58%  7 of 12".
fn line(p: &mut ChildSpawnerCommands, f: &UiFonts, symbol: Option<char>, name: &str, won: Won, even: f64) {
    p.spawn(Node { flex_shrink: 0.0, ..row(10.0) }).with_children(|r| {
        if let Some(letter) = symbol {
            r.spawn(mana_text(format!("{{{letter}}}"), 14.0, theme::text_body()));
        }
        let node = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, overflow: Overflow::clip(), ..default() };
        r.spawn(node).with_child((text(f, name, 14.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
        share_bar(r, won.share(), even, 200.0);
        let cell = |width: f32| Node { width: Val::Px(width), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() };
        let share = if won.of == 0 { "–".into() } else { percent(won.share()) };
        r.spawn(cell(44.0)).with_child(text(f, share, 14.0, theme::TEXT_PRIMARY));
        r.spawn(cell(80.0)).with_child(note(f, format!("{} of {}", won.won, won.of)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_tells_the_colors_of_its_deck() {
        for (name, colors) in [
            ("Lightning Bolt", "R"),
            ("Tundra", "WU"),
            ("Forest", "G"),
            ("City of Brass", ""),
            ("Sol Ring", ""),
            ("Lightning Helix", "WR"),
        ] {
            assert_eq!(letters(says(&crabomination::catalog::lookup_arc_by_name(name).unwrap())), colors, "{name}");
        }
    }

    fn game(won: bool, first: bool, against: &str, opponent: &str, drawn: &[&str]) -> MatchRecord {
        let drawn = drawn.iter().map(|name| name.to_string()).collect();
        let (opponents, against) = (vec![opponent.into()], vec![against.into()]);
        MatchRecord { won: Some(won), first: Some(first), against, opponents, drawn, turns: 8, ..MatchRecord::default() }
    }

    #[test]
    fn games_add_up() {
        let games = [
            game(true, true, "R", "Marn: Burn (R)", &["Shock", "Opt"]),
            game(true, true, "RG", "Bot 1: Burn (R)", &["Shock", "Opt"]),
            game(true, false, "", "Ann", &["Shock"]),
            game(false, false, "U", "Tock: Burn (R)", &["Opt", "Ponder"]),
        ];
        let it = Numbers::of(games.iter());
        let won = |won, of| Won { won, of };
        assert_eq!((it.all, it.first, it.second, it.even()), (won(3, 4), won(2, 2), won(1, 2), 0.5));
        assert_eq!(it.colors, [won(0, 0), won(0, 1), won(0, 0), won(2, 2), won(1, 1)]);
        assert_eq!(it.against, [("Burn (R)".to_string(), won(2, 3))], "once is too little to tell");
        assert_eq!(it.cards, [("Shock".to_string(), won(3, 3)), ("Opt".to_string(), won(2, 3))]);
        assert_eq!([across("Ann: the Great"), across("Count Ilyan (WB)")], ["Ann: the Great", "Count Ilyan (WB)"]);
        // A table of four has one winner.
        let pod = MatchRecord { place: Some((3, 4)), ..game(false, true, "", "", &[]) };
        assert_eq!(Numbers::of([&pod].into_iter()).even(), 0.25);
    }
}
