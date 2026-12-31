//! Back over a draft, pick by pick: what was in each pack, what was taken of it,
//! what a bot would have, and which cards came around again. The draft's page
//! after it (`crate::runs`), its deck screen and the deck builder at a table open
//! it with a [`LookBackButton`].

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crabomination::cube::CardFactory;
use crabomination::draft::POD_SIZE;
use serde::{Deserialize, Serialize};

use crate::menu::AppState;
use crate::runs::{Runs, Source};
use crate::systems::draft::{DraftSession, card_width, cards, names, pick_ranks};
use crate::systems::ui_card_hover::UiCardHover;
use crate::theme::{self, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look as Style, all_of, button, column, count, heading, note, row, tag, text};

/// One pick.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Look {
    /// The round of packs, from 1.
    pub(crate) round: u32,
    pack: Vec<String>,
    /// The places in it of what was taken: mostly one.
    pub(crate) took: Vec<usize>,
}

impl Look {
    pub(crate) fn of(round: u32, pack: &[CardFactory], took: Vec<usize>) -> Self {
        Look { round, pack: names(pack), took }
    }
}

/// The picks of the last draft at a table, which is over once its deck is built.
#[derive(Resource, Default)]
pub(crate) struct LastDraft {
    /// The table's.
    pub(crate) code: String,
    pub(crate) looks: Vec<Look>,
}

impl LastDraft {
    /// Whether it was at the table with this `code`.
    pub(crate) fn was_at(&self, code: &str) -> bool {
        self.code == code && !self.looks.is_empty()
    }
}

/// Shows the way back over the draft that the screen is about.
#[derive(Component)]
pub(crate) struct LookBackButton;

/// A pick to show.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    /// "Pack 2, pick 5".
    title: String,
    pack: Vec<String>,
    took: Vec<usize>,
    /// Each card's place in the order a bot would take them.
    ranks: Vec<usize>,
    /// The cards that were still there when the pack came around, by their places.
    /// `None`: it didn't.
    stayed: Option<Vec<usize>>,
    /// The pack was seen before: at which pick, and what the others took since.
    since: Option<(usize, Vec<String>)>,
}

impl Shown {
    /// Whether a bot would have done the same.
    fn agrees(&self) -> bool {
        self.took.first().is_some_and(|at| self.ranks.get(*at) == Some(&0))
    }

    fn taken(&self) -> Option<&str> {
        self.pack.get(*self.took.first()?).map(String::as_str)
    }

    fn bots(&self) -> Option<&str> {
        self.pack.get(self.ranks.iter().position(|rank| *rank == 0)?).map(String::as_str)
    }
}

/// The places in `pack` of the cards of `later`, if it has them all.
fn places(pack: &[String], later: &[String]) -> Option<Vec<usize>> {
    let mut used = vec![false; pack.len()];
    let mut place = |name: &String| {
        let at = (0..pack.len()).find(|at| !used[*at] && pack[*at] == *name)?;
        used[at] = true;
        Some(at)
    };
    later.iter().map(&mut place).collect()
}

/// `None`: this version of the game doesn't have all of the cards.
fn show_all(looks: &[Look]) -> Option<Vec<Shown>> {
    let mut picks: Vec<CardFactory> = Vec::new();
    let mut shown: Vec<Shown> = Vec::new();
    for (i, look) in looks.iter().enumerate() {
        let pick = looks[..i].iter().filter(|before| before.round == look.round).count() + 1;
        let pack = cards(&look.pack)?;
        let ranks = pick_ranks(&pack, &picks);
        picks.extend(look.took.iter().filter_map(|at| pack.get(*at)));
        let comes = looks.get(i + POD_SIZE).filter(|later| later.round == look.round);
        let stayed = comes.and_then(|later| places(&look.pack, &later.pack));
        let was = i.checked_sub(POD_SIZE).filter(|was| shown[*was].stayed.is_some());
        let since = was.map(|was| {
            let before = &shown[was];
            let gone = |at: &usize| !before.took.contains(at) && !before.stayed.iter().flatten().any(|there| there == at);
            (pick - POD_SIZE, (0..before.pack.len()).filter(gone).map(|at| before.pack[at].clone()).collect())
        });
        shown.push(Shown {
            title: format!("Pack {}, pick {pick}", look.round),
            pack: look.pack.clone(),
            took: look.took.clone(),
            ranks,
            stayed,
            since,
        });
    }
    Some(shown)
}

/// The way back, while it is open.
#[derive(Resource, Default)]
pub(crate) struct LookBack {
    picks: Vec<Shown>,
    at: usize,
}

#[derive(Component)]
struct Root;

/// The list of picks, which stays where it is scrolled to.
#[derive(Component)]
struct List;

#[derive(Component, Clone, Copy)]
enum Act {
    At(usize),
    Close,
}

pub(crate) struct LookBackPlugin;

impl Plugin for LookBackPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LookBack>().init_resource::<LastDraft>();
        for state in [AppState::Drafting, AppState::Run, AppState::DeckBuilder, AppState::Lobby] {
            app.add_systems(OnExit(state.clone()), close);
            app.add_systems(Update, (open, act, sync).chain().run_if(in_state(state)));
        }
    }
}

/// Run condition: the keys aren't its own.
pub(crate) fn not_looking_back(back: Option<Res<LookBack>>, mut wait: Local<u8>) -> bool {
    crate::ui_kit::keys_are_free(back.is_some_and(|back| !back.picks.is_empty()), &mut wait)
}

fn open(
    buttons: Query<&Interaction, (Changed<Interaction>, With<LookBackButton>)>,
    session: Option<Res<DraftSession>>,
    runs: Option<Res<Runs>>,
    last: Res<LastDraft>,
    state: Res<State<AppState>>,
    mut back: ResMut<LookBack>,
) {
    if !buttons.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    let of_run = || match &runs.as_ref()?.opened()?.from {
        Source::Draft(draft) => Some(&draft.looks),
        Source::Sealed(_) => None,
    };
    let looks = match (&session, state.get()) {
        (Some(session), _) => &session.looks,
        (None, AppState::Run) => of_run().unwrap_or(&last.looks),
        _ => &last.looks,
    };
    *back = LookBack { picks: show_all(looks).unwrap_or_default(), at: 0 };
}

fn close(mut back: ResMut<LookBack>, mut commands: Commands, roots: Query<Entity, With<Root>>) {
    back.picks.clear();
    for root in &roots {
        commands.entity(root).despawn();
    }
}

fn act(pressed: Query<(&Interaction, &Act), Changed<Interaction>>, mut keys: MessageReader<KeyboardInput>, mut back: ResMut<LookBack>) {
    let key = keys.read().filter(|k| k.state.is_pressed()).last().map(|k| k.logical_key.clone());
    if back.picks.is_empty() {
        return;
    }
    let (at, last) = (back.at, back.picks.len() - 1);
    let pressed = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    match pressed.or_else(|| match key? {
        Key::Escape => Some(Act::Close),
        Key::ArrowLeft | Key::ArrowUp => Some(Act::At(at.saturating_sub(1))),
        Key::ArrowRight | Key::ArrowDown => Some(Act::At(at + 1)),
        Key::Home => Some(Act::At(0)),
        Key::End => Some(Act::At(last)),
        _ => None,
    }) {
        Some(Act::Close) => back.picks.clear(),
        Some(Act::At(to)) if to.min(last) != at => back.at = to.min(last),
        _ => {}
    }
}

const SIDE_W: f32 = 330.0;

#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    back: Res<LookBack>,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    windows: Query<&Window>,
    ui_scale: Res<UiScale>,
    roots: Query<Entity, With<Root>>,
    lists: Query<&ScrollPosition, With<List>>,
) {
    if !back.is_changed() {
        return;
    }
    let scrolled = lists.iter().next().map(|at| at.0).unwrap_or_default();
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some(shown) = back.picks.get(back.at) else { return };
    let window = windows.single().map(|w| Vec2::new(w.width(), w.height()) / ui_scale.0).unwrap_or(Vec2::new(1280.0, 720.0));
    let f = &*fonts;
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..column(0.0)
    };
    let above = GlobalZIndex(theme::layer::MODAL);
    commands.spawn((whole, BackgroundColor(theme::panel_bg().with_alpha(1.0)), above, Root, Button)).with_children(|root| {
        let bar = Node {
            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
            justify_content: JustifyContent::SpaceBetween,
            flex_shrink: 0.0,
            ..row(16.0)
        };
        root.spawn((bar, BackgroundColor(theme::PANEL_BG_RAISED))).with_children(|r| {
            r.spawn(row(16.0)).with_children(|r| {
                r.spawn(heading(f, shown.title.clone(), 20.0));
                r.spawn(text(f, story(shown), 14.0, theme::text_body()));
            });
            r.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
                if back.at > 0 {
                    button(r, f, "Back", Style::Plain, Act::At(back.at - 1));
                }
                if back.at + 1 < back.picks.len() {
                    button(r, f, "Next Pick", Style::Primary, Act::At(back.at + 1));
                }
                button(r, f, "Close", Style::Quiet, Act::Close);
            });
        });
        root.spawn(Node { flex_grow: 1.0, min_height: Val::ZERO, ..default() }).with_children(|r| {
            let room = Vec2::new(window.x - SIDE_W - 40.0, window.y - 120.0);
            let w = card_width(Vec2::new(room.x, room.y - 26.0 * 3.0), shown.pack.len().max(1)).min(260.0);
            let grid = Node {
                flex_grow: 1.0,
                min_width: Val::ZERO,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                align_content: AlignContent::Center,
                column_gap: Val::Px(10.0),
                row_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(12.0)),
                overflow: Overflow::scroll_y(),
                ..default()
            };
            r.spawn((grid, bevy::ui_widgets::ScrollArea)).with_children(|grid| {
                for at in 0..shown.pack.len() {
                    tile(grid, &assets, f, shown, at, w);
                }
            });
            all_picks(r, f, &back, scrolled);
        });
    });
}

/// What there is to say of a pick, in a line.
fn story(shown: &Shown) -> String {
    let same = match (shown.agrees(), shown.bots()) {
        _ if shown.pack.len() == 1 => "The last card of the pack.".into(),
        (false, Some(bots)) => format!("A bot would have taken {bots}."),
        _ => "A bot would have taken it too.".into(),
    };
    let since = shown.since.as_ref().map(|(pick, gone)| {
        let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
        format!(" You saw this pack at pick {pick}; since then {} went.", if gone.is_empty() { "nothing".into() } else { all_of(&gone) })
    });
    same + &since.unwrap_or_default()
}

fn tile(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, shown: &Shown, at: usize, w: f32) {
    let name = &shown.pack[at];
    let taken = shown.took.contains(&at);
    p.spawn(Node { align_items: AlignItems::Center, ..column(3.0) }).with_children(|c| {
        let node = Node {
            width: Val::Px(w),
            height: Val::Px(w * 88.0 / 63.0),
            border: UiRect::all(Val::Px(if taken { 4.0 } else { 0.0 })),
            border_radius: BorderRadius::all(Val::Percent(5.6)),
            flex_shrink: 0.0,
            ..default()
        };
        let edge = BorderColor::all(theme::ACCENT_GOLD);
        c.spawn((Button, node, BackgroundColor(theme::FIELD_BG), edge, UiCardHover::card(name, None))).with_children(|tile| {
            let inner = Node { padding: UiRect::all(Val::Px(6.0)), width: Val::Percent(100.0), ..default() };
            tile.spawn((inner, Pickable::IGNORE)).with_child(text(f, name, 12.0, theme::text_body()));
            let over = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
            let texture: Handle<Image> = assets.load(crate::scryfall::card_asset_path(name));
            tile.spawn((ImageNode { image: texture, ..default() }, over, Pickable::IGNORE));
        });
        c.spawn(Node { height: Val::Px(20.0), ..row(4.0) }).with_children(|r| {
            if taken {
                tag(r, f, "You took it", theme::chip_resource());
            }
            if shown.ranks.get(at) == Some(&0) {
                tag(r, f, "Bot pick", theme::chip_status());
            }
            if shown.stayed.as_ref().is_some_and(|there| there.contains(&at)) {
                tag(r, f, "Came back", theme::BUTTON_INFO_BG);
            }
        });
    });
}

/// Every pick, to go to.
fn all_picks(p: &mut ChildSpawnerCommands, f: &UiFonts, back: &LookBack, scrolled: Vec2) {
    let node = Node { width: Val::Px(SIDE_W), flex_shrink: 0.0, padding: UiRect::all(Val::Px(10.0)), ..column(6.0) };
    p.spawn((node, BackgroundColor(theme::PANEL_BG_SUNKEN))).with_children(|p| {
        let same = back.picks.iter().filter(|pick| pick.agrees()).count();
        p.spawn(text(f, format!("{}, {same} of them a bot's too", count(back.picks.len(), "pick")), 14.0, theme::ACCENT_GOLD));
        p.spawn(note(f, "Next to those that weren't: what a bot would have taken."));
        let list = Node { flex_grow: 1.0, min_height: Val::ZERO, overflow: Overflow::scroll_y(), ..column(1.0) };
        p.spawn((list, bevy::ui_widgets::ScrollArea, ScrollPosition(scrolled), List)).with_children(|list| {
            for (i, pick) in back.picks.iter().enumerate() {
                let bg = if i == back.at { theme::BUTTON_INFO_BG } else { theme::FIELD_BG };
                let node = Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::SpaceBetween,
                    overflow: Overflow::clip(),
                    ..row(8.0)
                };
                let taken = pick.taken().unwrap_or("nothing");
                list.spawn((Button, node, BackgroundColor(bg), theme::HoverTint::new(bg), Act::At(i))).with_children(|r| {
                    let number = pick.title.trim_start_matches("Pack ").replace(", pick ", ".");
                    r.spawn((text(f, format!("{number}  {taken}"), 12.5, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
                    if let Some(bots) = pick.bots().filter(|_| !pick.agrees()) {
                        r.spawn((text(f, bots, 11.0, theme::text_muted()), TextLayout::no_wrap()));
                    }
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::MatchFormat;
    use crate::systems::draft::Plan;
    use crabomination::draft::PickAction;

    /// Which cards came around again, what went in between, and where a bot
    /// would have done the same.
    #[test]
    fn a_draft_is_looked_back_at() {
        let mut session = DraftSession::new(Plan::of(MatchFormat::Sos));
        for i in 0..20 {
            let bots = crabomination::draft::bot_pick(session.user_pack(), session.user_picks()).unwrap();
            let pick = if i == 2 { (bots + 1) % session.user_pack().len() } else { bots };
            session.advance(PickAction::Take(pick));
        }
        let shown = show_all(&session.looks).unwrap();
        assert_eq!(shown.len(), 20);
        assert_eq!((shown[2].agrees(), shown[3].agrees(), shown[16].title.as_str()), (false, true, "Pack 2, pick 2"));
        assert_eq!(session.looks[2].pack.get(session.looks[2].took[0]).map(String::as_str), shown[2].taken());
        // Seven of the first pack came back: one was ours, and seven others'.
        assert_eq!(shown[0].stayed.as_ref().map(Vec::len), Some(7));
        assert_eq!(shown[8].since.as_ref().map(|(pick, gone)| (*pick, gone.len())), Some((1, 7)));
        assert!(!shown[8].since.as_ref().unwrap().1.iter().any(|name| Some(name.as_str()) == shown[0].taken()) || shown[0].pack.len() < 15);
        assert!(shown[7].stayed.is_none() && shown[7].since.is_none(), "it was seen once");
        assert!(story(&shown[8]).contains("You saw this pack at pick 1; since then "));
    }
}
