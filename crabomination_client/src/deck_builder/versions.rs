//! The versions of a saved deck (`crate::deck_versions`): what each changed, how it has
//! done in the player's matches and when bots tested it, and the way back to it.

use std::sync::Arc;

use bevy::prelude::*;

use super::cards::Cards;
use super::deck::{Deck, Part, is_basic};
use super::screen::{OPAQUE, hover, option};
use super::{Act, Bench, Over, net};
use crate::deck_versions::{self, Tested, Version, print_of};
use crate::menu::MatchFormat;
use crate::players::days_ago;
use crate::systems::match_history::{MatchHistory, Tally, now_secs};
use crate::theme::{self, UiFonts};
use crate::ui_button::Button;
use crate::ui_kit::{Look, Pick, body, button, column, count, note, panel, percent, pick, row, text, with_node};

/// The versions of the deck on the bench, the newest first, and the one looked at.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Versions {
    all: Arc<Vec<Row>>,
    chosen: usize,
    /// Show how it differs from the deck as it is now, rather than from the one before.
    from_now: bool,
}

#[derive(PartialEq, Debug)]
struct Row {
    /// 1 is the first.
    n: usize,
    /// "3 days ago".
    when: String,
    deck: Deck,
    change: Change,
    /// What has the same cards, and is older.
    same: Option<usize>,
    /// The matches played with these cards.
    matches: Tally,
    tested: Option<Tested>,
    /// Its chance in Commander, as the deck builder estimates it.
    wins: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    Show,
    Look(usize),
    FromNow(bool),
    GoBack,
}

type Cardlist = Vec<(u32, &'static str)>;

/// The cards that came and those that went: in the deck, and in its sideboard.
#[derive(Clone, PartialEq, Debug, Default)]
struct Change {
    came: Cardlist,
    went: Cardlist,
    side_came: Cardlist,
    side_went: Cardlist,
}

impl Change {
    fn between(was: &Deck, now: &Deck) -> Change {
        let more = |a: &Deck, b: &Deck, parts: &[Part]| {
            let of = |deck: &Deck, name: &str| parts.iter().map(|part| deck.copies(*part, name)).sum::<u32>();
            let mut names: Vec<&'static str> = parts.iter().flat_map(|part| a.pile(*part)).map(|(name, _)| *name).collect();
            names.sort_by_key(|name| (is_basic(name), *name));
            names.dedup();
            let more = names.into_iter().map(|name| (of(a, name).saturating_sub(of(b, name)), name));
            more.filter(|(n, _)| *n > 0).collect::<Cardlist>()
        };
        let main = [Part::Commander, Part::Main, Part::Attractions];
        let mut change = Change { came: more(now, was, &main), went: more(was, now, &main), ..Change::default() };
        // The rest of a pool is no sideboard to speak of.
        if was.side_size().max(now.side_size()) <= super::deck::SIDEBOARD {
            (change.side_came, change.side_went) = (more(now, was, &[Part::Side]), more(was, now, &[Part::Side]));
        }
        change
    }

    fn is_none(&self) -> bool {
        *self == Change::default()
    }

    /// "+3 −3".
    fn size(&self) -> String {
        let all = |a: &Cardlist, b: &Cardlist| a.iter().chain(b).map(|(n, _)| n).sum::<u32>();
        format!("+{} −{}", all(&self.came, &self.side_came), all(&self.went, &self.side_went))
    }
}

impl Versions {
    fn of(kept: Vec<Version>, history: &MatchHistory, cards: &Cards) -> Versions {
        let played = history.by_list();
        let now = now_secs();
        let mut prints: Vec<u64> = Vec::new();
        let mut before = Deck::default();
        let mut all = Vec::new();
        // Like a match, a test is of the cards: of every version that has them.
        let tests: Vec<(u64, Tested)> = kept.iter().rev().filter_map(|one| Some((print_of(&one.text), one.tested?))).collect();
        for (i, version) in kept.into_iter().enumerate() {
            let (print, deck) = (print_of(&version.text), Deck::read(&version.text));
            let change = Change::between(&before, &deck);
            before = deck.clone();
            let same = prints.iter().position(|other| *other == print).map(|i| i + 1);
            prints.push(print);
            all.push(Row {
                n: i + 1,
                when: if version.saved == 0 { "earlier".into() } else { days_ago(version.saved, now) },
                change,
                same,
                matches: played.iter().find(|(list, _)| *list == print).map(|(_, tally)| tally.clone()).unwrap_or_default(),
                tested: tests.iter().find(|(list, _)| *list == print).map(|(_, tested)| *tested),
                wins: deck.ruling(MatchFormat::COMMANDER).is_ready().then(|| net::wins(&deck, cards)),
                deck,
            });
        }
        all.reverse();
        Versions { all: Arc::new(all), chosen: 0, from_now: false }
    }
}

#[cfg(test)]
impl Versions {
    /// Those listed, as a test reads them.
    pub(super) fn lines(&self) -> Vec<String> {
        let line = |row: &Row| {
            let what = row.same.map_or(row.change.size(), |n| format!("as {n}"));
            let done = if row.matches.played() > 0 { format!(", {}", row.matches.score()) } else { String::new() };
            let tested = row.tested.map_or(String::new(), |t| format!(", bots {} of {}", t.won, t.of));
            format!("{}: {}, {what}{done}{tested}", row.n, row.when)
        };
        self.all.iter().map(line).collect()
    }
}

/// Do what was pressed.
pub(super) fn act(step: Step, bench: &mut Bench, cards: &Cards, history: &MatchHistory) {
    if step == Step::Show {
        let kept = bench.saved.as_deref().map(deck_versions::of).unwrap_or_default();
        if kept.is_empty() {
            bench.said = "Save the deck first: every save is a version of it.".into();
        } else {
            bench.over = Some(Over::Versions(Versions::of(kept, history, cards)));
        }
        return;
    }
    let Some(Over::Versions(shown)) = &mut bench.over else { return };
    match step {
        Step::Show => {}
        Step::Look(i) => shown.chosen = i.min(shown.all.len().saturating_sub(1)),
        Step::FromNow(on) => shown.from_now = on,
        Step::GoBack => {
            let Some(row) = shown.all.get(shown.chosen) else { return };
            let (n, newest, deck) = (row.n, shown.all.len(), row.deck.clone());
            let had = bench.unsaved();
            bench.over = None;
            bench.change(|old| *old = deck);
            bench.said = match bench.save() {
                Err(why) => why,
                Ok(()) => {
                    let as_new = if n == newest { String::new() } else { format!(", saved as version {}", newest + 1) };
                    let undo = if had { " Undo brings back the changes you hadn't saved." } else { "" };
                    format!("The deck is as it was in version {n} again{as_new}.{undo}")
                }
            };
        }
    }
}

pub(super) fn spawn(p: &mut ChildSpawnerCommands, f: &UiFonts, bench: &Bench, format: MatchFormat, shown: &Versions) {
    let Some(row_of) = shown.all.get(shown.chosen) else { return };
    let scroll = |gap: f32| (Node { min_height: Val::ZERO, flex_grow: 1.0, flex_basis: Val::ZERO, overflow: Overflow::scroll_y(), ..column(gap) }, bevy::ui_widgets::ScrollArea);
    let title = format!("Versions of {}", bench.saved.as_deref().unwrap_or("your deck"));
    let mut panel = panel(p, f, &title, |p| {
        p.spawn(Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_height: Val::ZERO, align_items: AlignItems::Stretch, ..row(16.0) })
            .with_children(|r| {
                r.spawn(Node { width: Val::Px(300.0), flex_shrink: 0.0, ..column(0.0) }).with_children(|c| {
                    c.spawn(scroll(4.0)).with_children(|list| {
                        for (i, one) in shown.all.iter().enumerate() {
                            listed(list, f, i, one, i == shown.chosen);
                        }
                    });
                });
                r.spawn(Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_width: Val::ZERO, ..column(8.0) }).with_children(|c| {
                    about(c, f, row_of);
                    c.spawn(Node { flex_shrink: 0.0, margin: UiRect::top(Val::Px(4.0)), ..row(4.0) }).with_children(|r| {
                        for (from_now, label) in [(false, "What It Changed"), (true, "Compared with Now")] {
                            option(r, f, label, shown.from_now == from_now, Act::Versions(Step::FromNow(from_now)));
                        }
                    });
                    let now = Change::between(&bench.deck, &row_of.deck);
                    c.spawn(scroll(6.0)).with_children(|c| {
                        if shown.from_now {
                            let labels = ["Only in this version", "Only in the deck now"];
                            changes(c, f, &now, labels, "It has the same cards as the deck now.");
                        } else if row_of.n == 1 {
                            c.spawn(body(f, format!("The first version that was kept: {}.", count(row_of.deck.size(), "card"))));
                        } else {
                            changes(c, f, &row_of.change, ["Came in", "Went out"], "The same cards as the version before.");
                        }
                    });
                });
            });
        let differs = !Change::between(&bench.deck, &row_of.deck).is_none();
        p.spawn(Node { flex_shrink: 0.0, margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            if differs {
                button(r, f, format!("Go Back to Version {}", row_of.n), Look::Primary, Act::Versions(Step::GoBack));
            }
            button(r, f, "Close", if differs { Look::Quiet } else { Look::Primary }, Act::CloseOver);
            if format.is_commander() {
                r.spawn(note(f, "Chance: against stock decks, by the computer's estimate."));
            }
        });
    });
    panel.insert(OPAQUE);
    with_node(panel, |mut n| (n.width, n.height, n.max_height) = (Val::Px(820.0), Val::Px(560.0), Val::Percent(100.0)));
}

/// A version in the list: when it was saved, how much it changed, and how it has done.
fn listed(list: &mut ChildSpawnerCommands, f: &UiFonts, i: usize, one: &Row, chosen: bool) {
    let changed = match one.same {
        Some(other) => format!("Same cards as version {other}"),
        None if one.n == 1 => "The first".into(),
        None => one.change.size(),
    };
    let done = match one.matches.played() {
        0 => String::new(),
        _ => format!("{} ({}%)", one.matches.score(), one.matches.rate()),
    };
    let mut entry = pick(list, f, &format!("Version {}, {}", one.n, one.when), Some(&changed), Act::Versions(Step::Look(i)));
    entry.insert(Pick(chosen)).with_children(|p| {
        p.spawn((
            Node { position_type: PositionType::Absolute, right: Val::Px(12.0), bottom: Val::Px(7.0), ..default() },
            Pickable::IGNORE,
            children![text(f, done, 13.0, theme::ACCENT_GOLD)],
        ));
    });
    with_node(entry, |mut n| n.flex_shrink = 0.0);
}

/// How a version has done, in a line for each who tried it.
fn about(c: &mut ChildSpawnerCommands, f: &UiFonts, one: &Row) {
    let mut line = |label: &str, value: String, more: String| {
        c.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::Baseline, ..row(8.0) }).with_children(|r| {
            r.spawn((Node { width: Val::Px(120.0), flex_shrink: 0.0, ..default() }, children![body(f, label)]));
            r.spawn(text(f, value, 16.0, theme::ACCENT_GOLD));
            r.spawn(note(f, more));
        });
    };
    match one.matches.played() {
        0 => line("Your matches", "–".into(), "none played with it yet".into()),
        n => line("Your matches", format!("{}%", one.matches.rate()), format!("{} in {n} played", one.matches.score())),
    }
    match one.tested {
        None => line("Bots' test", "–".into(), "Test Deck in the deck builder plays it".into()),
        Some(Tested { won, of, seats }) => {
            let share = percent(f64::from(won) / f64::from(of.max(1)));
            line("Bots' test", share, format!("of {of} games, where an even share is {}%", 100 / seats.max(1)));
        }
    }
    if let Some(wins) = one.wins {
        line("Chance", percent(f64::from(wins)), format!("at a table with {} stock decks", net::POD - 1));
    }
}

fn changes(c: &mut ChildSpawnerCommands, f: &UiFonts, change: &Change, labels: [&str; 2], none: &str) {
    if change.is_none() {
        c.spawn(body(f, none));
        return;
    }
    let sides = [[&change.came, &change.went], [&change.side_came, &change.side_went]];
    for (i, [came, went]) in sides.into_iter().enumerate() {
        if came.is_empty() && went.is_empty() {
            continue;
        }
        if i == 1 {
            c.spawn((text(f, "In the sideboard", 13.0, theme::ACCENT_GOLD), Node { margin: UiRect::top(Val::Px(6.0)), ..default() }));
        }
        c.spawn(Node { align_items: AlignItems::FlexStart, flex_shrink: 0.0, ..row(16.0) }).with_children(|r| {
            for (cards, label, tone) in [(came, labels[0], theme::text_good()), (went, labels[1], theme::text_danger())] {
                r.spawn(Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_width: Val::ZERO, ..column(2.0) }).with_children(|c| {
                    c.spawn(text(f, label, 13.0, tone));
                    if cards.is_empty() {
                        c.spawn(body(f, "Nothing"));
                    }
                    for (n, name) in cards {
                        c.spawn((Button, Node::default(), hover(name), children![body(f, format!("{n} {name}"))]));
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A commander that goes into the deck hasn't left it, and the rest of a pool is no
    /// sideboard.
    #[test]
    fn a_change_is_what_came_and_went() {
        let of = |was: &str, now: &str| Change::between(&Deck::read(was), &Deck::read(now));
        let change = of("Deck\n4 Shock\n20 Mountain\n", "Deck\n3 Shock\n21 Mountain\n2 Lightning Bolt\n\nSideboard\n1 Shock\n");
        assert_eq!(change.came, [(2, "Lightning Bolt"), (1, "Mountain")], "the basic lands last");
        assert_eq!((change.went.as_slice(), change.side_came.as_slice()), (&[(1, "Shock")][..], &[(1, "Shock")][..]));
        assert_eq!(change.size(), "+4 −1");
        let led = of("Deck\n1 Krenko, Mob Boss\n1 Shock\n", "Commander\n1 Krenko, Mob Boss\n\nDeck\n1 Shock\n");
        assert!(led.is_none(), "{led:?}");
        let pool = of("Deck\n1 Shock\n\nSideboard\n20 Lava Spike\n", "Deck\n1 Lava Spike\n\nSideboard\n19 Lava Spike\n1 Shock\n");
        assert_eq!((pool.size().as_str(), pool.side_came.len()), ("+1 −1", 0));
    }
}
