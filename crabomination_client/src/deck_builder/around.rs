//! A whole deck around a card: the player picks the card, what it is to be played in
//! and how strong it may be, and `crabomination::deck_around` does the rest. What comes
//! of it is a change like any other, to be undone, worked on, or had again with other
//! cards.

use bevy::prelude::*;
use crabomination::bracket::{self, Verdict};
use crabomination::cube::{CardFactory, card_def};
use crabomination::deck_around::{self, Game, Made, Wish};
use crabomination::deck_odds;
use crabomination::format::{CardPool, CommanderKind};

use super::cards::Cards;
use super::deck::{Deck, Part};
use super::net::{POD, Thought, score};
use super::screen::{OPAQUE, option};
use super::{Act, Bench, Over, Seek};
use crate::menu::{MatchFormat, MenuFields};
use crate::systems::hover_tip::HoverTip;
use crate::systems::lobby_ui::sentence;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{Look, all_of, body, button, card, column, note, panel, row, switch, text, with_node};

/// The bracket it starts at: where most people play.
const USUAL: u8 = 3;
const CARD_W: f32 = 210.0;
/// How many of the cards that the deck is about are shown.
const STARS: usize = 7;
const STAR_W: f32 = 92.0;

/// A deck to be built, and how far it is.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Plan {
    card: &'static str,
    pub(super) format: MatchFormat,
    bracket: u8,
    beyond: bool,
    /// How many were built before this one, each of other cards.
    luck: u64,
    stage: Stage,
}

#[derive(Clone, PartialEq, Debug)]
enum Stage {
    /// To be told what to build, and why it couldn't, if it has been.
    Choosing(Option<String>),
    Building,
    Built(Box<Done>),
}

/// The deck that came of it, for the player to hear about.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Done {
    leads: Vec<&'static str>,
    stars: Vec<&'static str>,
    of: Vec<(usize, String)>,
    /// In Commander, its bracket and its chance at a table of stock decks.
    strength: Option<(Verdict, f32)>,
}

/// One being built, on a thread of its own.
pub(super) type Work = Thought<Result<(Deck, Done), String>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    Card(&'static str),
    For(MatchFormat),
    Bracket(u8),
    Beyond,
    Build,
    /// Another one for the same card.
    Another,
    /// Back to what to build.
    Change,
}

impl Plan {
    /// For this card, in what is being played if there can be a deck for it there, and
    /// otherwise as `last` time.
    fn of(card: &'static str, last: Option<&Plan>, format: MatchFormat, cards: &Cards) -> Plan {
        let (bracket, beyond) = last.map_or((USUAL, true), |last| (last.bracket, last.beyond));
        let mut plan = Plan { card, format, bracket, beyond, luck: 0, stage: Stage::Choosing(None) };
        let mut formats = std::iter::once(format).chain(formats());
        plan.format = formats.find(|format| plan.can(*format, cards).is_ok()).unwrap_or(format);
        plan.bracket = bracket.max(deck_around::lowest_bracket(card));
        plan
    }

    /// Whether there can be a deck for it in a format, of whichever bracket.
    fn can(&self, format: MatchFormat, cards: &Cards) -> Result<(), String> {
        let game = game(format, bracket::HIGHEST).ok_or("Decks for that are drafted")?;
        let card = cards.get(self.card).ok_or("No such card")?;
        deck_around::can_be_around(card_def(card.make), game)
    }

    fn build(&mut self, cards: &Cards) -> Option<Work> {
        let wish = Wish {
            around: cards.get(self.card)?.make,
            game: game(self.format, self.bracket)?,
            beyond: self.beyond,
            luck: self.luck,
        };
        self.stage = Stage::Building;
        Some(Thought::about(move || deck_around::build(wish).map(|made| (Deck::made(&made), Done::of(&made, wish.game)))))
    }
}

/// What a deck can be built for.
fn formats() -> impl Iterator<Item = MatchFormat> {
    let commanders = CommanderKind::BUILT.into_iter().map(MatchFormat::Commander);
    commanders.chain(CardPool::ALL.into_iter().map(MatchFormat::Constructed))
}

fn game(format: MatchFormat, bracket: u8) -> Option<Game> {
    let kind = format.commander().map(|kind| Game::Command(kind, bracket));
    kind.or_else(|| format.pool().map(Game::Sixty))
}

impl Done {
    fn of(made: &Made, game: Game) -> Done {
        let names = |cards: &[CardFactory]| cards.iter().map(|make| make().name).collect::<Vec<_>>();
        let leads = names(&made.commanders);
        let strength = matches!(game, Game::Command(CommanderKind::Commander, _)).then(|| {
            let verdict = bracket::check(leads.iter().copied().chain(names(&made.main)));
            (verdict, deck_odds::against_stock(score(&made.commanders, &made.main), POD))
        });
        let stars = made.stars.iter().take(STARS).copied().collect();
        Done { leads, stars, of: deck_around::made_of(made), strength }
    }
}

/// Do what was pressed.
pub(super) fn act(step: Step, bench: &mut Bench, cards: &Cards, playing: MatchFormat) {
    let bench = &mut *bench;
    if let Step::Card(card) = step {
        let plan = Plan::of(card, bench.planned.as_ref(), playing, cards);
        bench.over = Some(Over::Around(plan));
        return;
    }
    let Some(Over::Around(plan)) = &mut bench.over else { return };
    match step {
        Step::Card(_) => {}
        Step::For(format) => (plan.format, plan.luck, plan.stage) = (format, 0, Stage::Choosing(None)),
        Step::Bracket(n) => (plan.bracket, plan.luck, plan.stage) = (n, 0, Stage::Choosing(None)),
        Step::Beyond => (plan.beyond, plan.luck, plan.stage) = (!plan.beyond, 0, Stage::Choosing(None)),
        Step::Change => plan.stage = Stage::Choosing(None),
        Step::Build | Step::Another => {
            plan.luck += u64::from(step == Step::Another);
            bench.building = plan.build(cards);
        }
    }
    bench.planned = Some(plan.clone());
}

/// The deck on the bench once it is built: a new one, which is saved over no other.
pub(super) fn follow(mut bench: ResMut<Bench>, mut fields: ResMut<MenuFields>) {
    if bench.building.as_ref().is_none_or(|work| work.answer().is_none()) {
        return;
    }
    let bench = &mut *bench;
    let built = bench.building.take().and_then(|work| work.answer().cloned());
    let (Some(built), Some(Over::Around(plan))) = (built, &mut bench.over) else { return };
    match built {
        Err(why) => plan.stage = Stage::Choosing(Some(why)),
        Ok((deck, done)) => {
            plan.stage = Stage::Built(done.into());
            fields.play_with(plan.format);
            if bench.saved.take().is_some() || !bench.deck.is_empty() {
                bench.said = "This is a new deck. Undo brings back the cards that were here.".into();
            }
            (bench.name, bench.clean) = Default::default();
            (bench.seek, bench.side) = (Seek::Cards, false);
            bench.filter.text.clear();
            bench.change(|old| *old = deck);
        }
    }
}

/// The commander that a deck could be built for: there is nothing else yet.
pub(super) fn could_be_for(deck: &Deck) -> Option<&'static str> {
    match deck.pile(Part::Commander).as_slice() {
        [(name, 1)] if deck.pile(Part::Main).is_empty() => Some(name),
        _ => None,
    }
}

pub(super) fn spawn(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, plan: &Plan) {
    let Some(cards) = super::cards::ready() else { return };
    let title = match &plan.stage {
        Stage::Built(_) => format!("Your deck around {}", plan.card),
        _ => format!("A deck around {}", plan.card),
    };
    let mut shown = panel(p, f, &title, |p| {
        p.spawn(Node { align_items: AlignItems::FlexStart, ..row(18.0) }).with_children(|r| {
            let pictured = match &plan.stage {
                Stage::Built(done) => done.leads.first().copied().unwrap_or(plan.card),
                _ => plan.card,
            };
            card(r, f, assets, pictured, CARD_W);
            r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..column(8.0) }).with_children(|c| match &plan.stage {
                Stage::Built(done) => tell(c, f, plan, done),
                _ => choose(c, f, plan, cards),
            });
        });
        if let Stage::Built(done) = &plan.stage {
            p.spawn(body(f, "What it is about"));
            p.spawn(row(8.0)).with_children(|r| {
                for name in &done.stars {
                    card(r, f, assets, name, STAR_W);
                }
            });
        }
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            let step = |r: &mut ChildSpawnerCommands, label: &str, look: Look, step: Step| _ = button(r, f, label, look, Act::Around(step));
            match &plan.stage {
                Stage::Choosing(_) => {
                    step(r, "Build the Deck", Look::Primary, Step::Build);
                    button(r, f, "Another Card", Look::Plain, Act::Seek(Seek::Around));
                    button(r, f, "Cancel", Look::Quiet, Act::CloseOver);
                }
                Stage::Building => {
                    r.spawn(text(f, "Building it…", 14.0, theme::ACCENT_GOLD));
                    button(r, f, "Cancel", Look::Quiet, Act::CloseOver);
                }
                Stage::Built(_) => {
                    button(r, f, "Look at It", Look::Primary, Act::CloseOver);
                    step(r, "Build Another", Look::Plain, Step::Another);
                    step(r, "Change", Look::Plain, Step::Change);
                    button(r, f, "Another Card", Look::Quiet, Act::Seek(Seek::Around));
                }
            }
        });
    });
    shown.insert(OPAQUE);
    with_node(shown, |mut n| (n.width, n.max_height) = (Val::Px(760.0), Val::Percent(100.0)));
}

fn choose(c: &mut ChildSpawnerCommands, f: &UiFonts, plan: &Plan, cards: &Cards) {
    let wrapped = || Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(4.0), ..row(4.0) };
    let title = |c: &mut ChildSpawnerCommands, title: &str| _ = c.spawn(text(f, title, 14.0, theme::ACCENT_GOLD));
    title(c, "To play");
    for commanders in [true, false] {
        c.spawn(wrapped()).with_children(|r| {
            for format in formats().filter(|format| format.is_commander() == commanders) {
                match plan.can(format, cards) {
                    Ok(()) => option(r, f, format.label(), plan.format == format, Act::Around(Step::For(format))),
                    Err(why) => cannot(r, f, format.label(), why),
                }
            }
        });
    }
    match plan.format {
        MatchFormat::Commander(kind) => _ = c.spawn(note(f, kind.about())),
        MatchFormat::Constructed(pool) => _ = c.spawn(note(f, format!("Sixty cards. {}.", pool.about()))),
        _ => {}
    }
    if plan.format == MatchFormat::COMMANDER {
        title(c, "Up to bracket");
        let lowest = deck_around::lowest_bracket(plan.card);
        c.spawn(wrapped()).with_children(|r| {
            for n in 1..=bracket::HIGHEST {
                let label = format!("{n} {}", bracket::name(n));
                // The first two have the same rules.
                if lowest > n.max(2) {
                    cannot(r, f, &label, format!("{} is for bracket {lowest} and up", plan.card));
                } else {
                    option(r, f, &label, plan.bracket == n, Act::Around(Step::Bracket(n)));
                }
            }
        });
        let about = match plan.bracket {
            1 => "It shows off what it is about, whether that wins or not. The rules of it are those of bracket 2: ",
            _ => "",
        };
        c.spawn(note(f, sentence(&format!("{about}{}.", bracket::allows(plan.bracket)))));
    }
    let beyond = "Cards from other worlds than Magic's own may be in it";
    switch(c, f, "Universes Beyond", beyond, plan.beyond, Act::Around(Step::Beyond));
    if let Stage::Choosing(Some(why)) = &plan.stage {
        c.spawn(text(f, format!("{}.", why.trim_end_matches('.')), 14.0, theme::text_danger()));
    }
}

/// A choice that there isn't for this card.
fn cannot(r: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, why: String) {
    r.spawn((
        Node { padding: UiRect::axes(Val::Px(9.0), Val::Px(4.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
        crate::ui_button::Interaction::default(),
        HoverTip::new(why),
        children![text(f, label, 14.0, theme::text_muted().with_alpha(0.5))],
    ));
}

fn tell(c: &mut ChildSpawnerCommands, f: &UiFonts, plan: &Plan, done: &Done) {
    let led = match done.leads.as_slice() {
        [] => String::new(),
        leads => format!(", led by {}", all_of(leads)),
    };
    c.spawn(body(f, format!("A deck for {}{led}.", plan.format.label())));
    c.spawn(Node { margin: UiRect::vertical(Val::Px(4.0)), ..column(3.0) }).with_children(|c| {
        for (n, what) in &done.of {
            c.spawn(row(10.0)).with_children(|r| {
                r.spawn((
                    Node { width: Val::Px(26.0), justify_content: JustifyContent::FlexEnd, flex_shrink: 0.0, ..default() },
                    children![text(f, n.to_string(), 15.0, theme::ACCENT_GOLD)],
                ));
                r.spawn(body(f, what));
            });
        }
    });
    if let Some((verdict, wins)) = &done.strength {
        let n = verdict.bracket;
        let why = verdict.reasons.iter().map(|reason| reason.naming(3)).collect::<Vec<_>>().join("; ");
        let why = if why.is_empty() { String::new() } else { format!(" {}.", sentence(&why)) };
        c.spawn(body(f, format!("Bracket {n}, {}.{why}", bracket::name(n))));
        let even = 100 / POD;
        c.spawn(body(f, format!("Wins {:.0}% at a table with {} stock decks, where an even share is {even}%.", wins * 100.0, POD - 1)));
    }
    c.spawn(note(f, "It isn't saved yet. The numbers count some cards twice, like a creature that draws."));
}
