//! The deck picker: which deck each seat has in a game against bots.
//!
//! The button beside "Decks" on the menu opens it over the menu: a tab per
//! seat (you, then the bots), a search box, and a list of every stock deck
//! for the format ([`DeckKind`]) under a "Random" row and your saved decks
//! ([`crate::saved_decks`]). Clicking a row gives the selected seat that deck.
//! The choices are kept in [`MenuFields`] and dealt by [`crate::dealing`].
//!
//! Each row says how good the deck is, as far as the computer can tell: its
//! chance against other stock decks if bots play them all
//! (`crabomination::deck_odds`), and a Commander deck's bracket. A bot left on
//! Random is dealt a deck about as good as yours, so that one that wins three
//! games in five doesn't sit across from decks that win one in fifty.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::dealing::{DeckChoice, DeckKind, Strength, own_deck};
use crate::menu::{DecksButton, MenuFields, MenuRoot};
use crate::saved_decks::DeckName;
use crate::theme::{self, FIELD_BG_FOCUSED, HoverTint, RADIUS_BUTTON, UiFonts, button_selected_good_bg};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, Pick, button, column, note, panel, pick, row, set_text, text, with_node};

#[derive(Resource, Default)]
pub(crate) struct DeckPicker {
    pub(crate) open: bool,
    /// 0 is the player, 1.. the bots.
    seat: usize,
    query: String,
    /// The strongest first, instead of by name.
    best_first: bool,
    saved: Vec<SavedEntry>,
}

/// One of your saved decks, as the picker lists it.
#[derive(Clone)]
struct SavedEntry {
    name: DeckName,
    /// Its commanders, if it isn't named for them.
    detail: String,
    strength: Strength,
}

impl DeckPicker {
    /// Open on your own seat with an empty search, over the decks saved now.
    pub(crate) fn open(&mut self, kind: DeckKind) {
        kind.rate();
        *self = DeckPicker { open: true, saved: saved_decks(kind), best_first: self.best_first, ..default() };
    }
}

/// Your saved decks that can be played there.
fn saved_decks(kind: DeckKind) -> Vec<SavedEntry> {
    let entry = |d: crate::saved_decks::SavedDeck| {
        let deck = own_deck(kind, &d)?;
        let commanders = deck.commanders.iter().map(|f| f().name).collect::<Vec<_>>().join(" + ");
        let detail = if commanders == d.name { String::new() } else { commanders };
        Some(SavedEntry { name: d.name.into(), detail, strength: Strength::of(&deck.commanders, &deck.main) })
    };
    crate::saved_decks::load_all().into_iter().filter_map(entry).collect()
}

/// A deck in the list.
struct Row {
    choice: DeckChoice,
    name: String,
    detail: String,
    strength: Option<Strength>,
    chance: Option<f32>,
}

/// So many are listed: there are thousands of Commander decks.
const SHOWN: usize = 150;

/// The decks that the search finds, yours first; those of them that are shown
/// know their chances.
fn listed(picker: &DeckPicker, kind: DeckKind, strengths: Option<&[Strength]>, seats: usize) -> Vec<Row> {
    let words = picker.query.to_lowercase();
    let finds = |d: &&SavedEntry| {
        let key = format!("{} {}", d.name, d.detail).to_lowercase();
        words.split_whitespace().all(|word| key.contains(word))
    };
    let yours = picker.saved.iter().filter(finds).map(|d| Row {
        choice: DeckChoice::Saved(d.name.clone()),
        name: d.name.to_string(),
        detail: if d.detail.is_empty() { "yours".into() } else { format!("{} · yours", d.detail) },
        strength: Some(d.strength),
        chance: None,
    });
    let stock = kind.stock();
    let any = kind == DeckKind::Sixty(crabomination::format::CardPool::Any);
    let theirs = kind.field().into_iter().filter(|i| stock[*i].matches(&picker.query)).map(|i| Row {
        choice: DeckChoice::Stock(i),
        name: stock[i].name.into(),
        // The pool is what was picked.
        detail: if any || kind == DeckKind::Pod { stock[i].detail.clone() } else { String::new() },
        strength: strengths.map(|all| all[i]),
        chance: None,
    });
    let mut rows: Vec<Row> = yours.chain(theirs).collect();
    if picker.best_first {
        let score = |row: &Row| row.strength.map_or(f32::MIN, |s| s.score);
        rows.sort_by(|a, b| score(b).total_cmp(&score(a)));
    }
    for row in rows.iter_mut().take(SHOWN) {
        row.chance = row.strength.and_then(|s| s.chance(kind, seats));
    }
    rows
}

#[derive(Component)]
pub(crate) struct DeckPickerRoot;

#[derive(Component)]
pub(crate) struct SeatTab(usize);

#[derive(Component)]
pub(crate) struct SeatTabText(usize);

#[derive(Component)]
pub(crate) struct DeckRow(DeckChoice);

#[derive(Component)]
pub(crate) struct DeckList;

#[derive(Component)]
pub(crate) struct SearchText;

#[derive(Component)]
pub(crate) struct DoneButton;

/// List them by name, or the strongest first.
#[derive(Component)]
pub(crate) struct BestFirst(bool);

/// Longest search the box takes.
const MAX_QUERY: usize = 40;

/// The menu's button opens the picker on your own seat with an empty search.
pub(crate) fn open_deck_picker(
    q: Query<&Interaction, (Changed<Interaction>, With<DecksButton>)>,
    fields: Res<MenuFields>,
    mut picker: ResMut<DeckPicker>,
) {
    if let Some(kind) = DeckKind::of(fields.format)
        && q.iter().any(|i| *i == Interaction::Pressed)
    {
        picker.open(kind);
    }
}

/// Leaving the menu closes the picker (its overlay goes with the menu).
pub(crate) fn close_deck_picker(mut picker: ResMut<DeckPicker>) {
    picker.open = false;
}

/// What the list was made of.
type Listed = (String, bool, bool, bool);

/// Spawn the overlay when the picker opens and drop it when it closes;
/// rebuild the list whenever the search changes.
pub(crate) fn sync_deck_picker(
    mut commands: Commands,
    picker: Res<DeckPicker>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    roots: Query<Entity, With<DeckPickerRoot>>,
    lists: Query<Entity, With<DeckList>>,
    mut of: Local<Option<Listed>>,
) {
    let kind = DeckKind::of(fields.format).filter(|_| picker.open);
    let Some(kind) = kind else {
        for e in &roots {
            commands.entity(e).despawn();
        }
        *of = None;
        return;
    };
    let f = &*fonts;
    let seats = fields.seats_in(fields.format);
    if roots.is_empty() {
        spawn_overlay(&mut commands, f, kind, seats);
        *of = None;
        return; // the list container exists from next frame
    }
    // The Random row reads differently for your seat and a bot's.
    let strengths = kind.strengths();
    let key = (picker.query.clone(), picker.seat == 0, picker.best_first, strengths.is_some());
    if of.as_ref() == Some(&key) {
        return;
    }
    let Ok(list) = lists.single() else { return };
    *of = Some(key);
    let rows = listed(&picker, kind, strengths, seats);
    commands.entity(list).despawn_children();
    commands.entity(list).with_children(|l| {
        let detail = if picker.seat == 0 { "another each game" } else { "another each game, about as good as yours" };
        let random = Row {
            choice: DeckChoice::Random,
            name: "Random".into(),
            detail: detail.into(),
            strength: None,
            chance: None,
        };
        deck_row(l, f, kind, &random);
        for row in rows.iter().take(SHOWN) {
            deck_row(l, f, kind, row);
        }
        if rows.len() > SHOWN {
            let more = format!("And {} more. Type a name to find one.", rows.len() - SHOWN);
            l.spawn((note(f, more), Node { flex_shrink: 0.0, margin: UiRect::all(Val::Px(8.0)), ..default() }));
        }
    });
}

/// How wide the columns are after the name: the bracket's and the chance's.
const COLUMNS: [f32; 2] = [62.0, 48.0];

fn cell(width: f32) -> Node {
    Node { width: Val::Px(width), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() }
}

fn spawn_overlay(commands: &mut Commands, f: &UiFonts, kind: DeckKind, seats: usize) {
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let root =
        (whole, BackgroundColor(theme::OVERLAY_BG_HEAVY), GlobalZIndex(theme::layer::MODAL), DeckPickerRoot, MenuRoot);
    commands.spawn(root).with_children(|root| {
        let title = match kind {
            DeckKind::Pod => "Commander decks".to_string(),
            DeckKind::Sixty(pool) => format!("{} decks", pool.label()),
        };
        let window = panel(root, f, &title, |p| {
            // The selected seat is the one that gets the deck pressed.
            let tabs = Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), flex_shrink: 0.0, ..row(6.0) };
            p.spawn(tabs).with_children(|tabs| {
                for seat in 0..seats {
                    let mut tab = tabs.spawn((
                        Pick(false),
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(theme::FIELD_BG),
                        BorderColor::all(Color::NONE),
                        HoverTint::new(theme::FIELD_BG),
                        SeatTab(seat),
                    ));
                    tab.with_child((text(f, "", 13.0, theme::TEXT_PRIMARY), SeatTabText(seat)));
                }
            });
            p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
                r.spawn((
                    Node {
                        flex_grow: 1.0,
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                        border_radius: BorderRadius::all(RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(FIELD_BG_FOCUSED),
                    children![(text(f, "Search: _", 14.0, theme::TEXT_PRIMARY), SearchText)],
                ));
                pick(r, f, "By Name", None, BestFirst(false));
                pick(r, f, "Strongest First", None, BestFirst(true));
            });
            p.spawn(Node { padding: UiRect::axes(Val::Px(10.0), Val::ZERO), flex_shrink: 0.0, ..row(12.0) }).with_children(|r| {
                r.spawn((note(f, "Deck"), Node { flex_grow: 1.0, ..default() }));
                if kind == DeckKind::Pod {
                    r.spawn(cell(COLUMNS[0])).with_child(note(f, "Bracket"));
                }
                r.spawn(cell(COLUMNS[1])).with_child(note(f, "Wins"));
            });
            p.spawn((
                // What the rest leaves: with six seats, their tabs take two rows.
                Node {
                    height: Val::Px(400.0),
                    flex_shrink: 1.0,
                    min_height: Val::Px(0.0),
                    overflow: Overflow::scroll_y(),
                    ..column(2.0)
                },
                bevy::ui_widgets::ScrollArea,
                DeckList,
            ));
            let others = if seats == 2 { "another of these decks" } else { "others of these decks" };
            p.spawn(note(f, format!("Wins: how often it would beat {others}, by the computer's estimate from bot games.")));
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
                r.spawn(note(f, "Press a deck to give it to the player picked above. Esc closes."));
                button(r, f, "Done", Look::Primary, DoneButton);
            });
        });
        with_node(window, |mut n| {
            n.width = Val::Px(660.0);
            n.max_height = Val::Vh(98.0);
        });
    });
}

/// One row: the deck's name and what it is led by, and how good it is, in
/// columns.
fn deck_row(l: &mut ChildSpawnerCommands, f: &UiFonts, kind: DeckKind, deck: &Row) {
    l.spawn((
        Button,
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..row(12.0)
        },
        BackgroundColor(theme::FIELD_BG),
        HoverTint::new(theme::FIELD_BG),
        DeckRow(deck.choice.clone()),
    ))
    .with_children(|r| {
        let name = Node { flex_shrink: 0.0, max_width: Val::Px(330.0), overflow: Overflow::clip(), ..default() };
        r.spawn((name, Pickable::IGNORE))
            .with_child((text(f, deck.name.clone(), 13.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
        let detail = Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            justify_content: JustifyContent::FlexEnd,
            overflow: Overflow::clip(),
            ..default()
        };
        r.spawn((detail, Pickable::IGNORE)).with_child((note(f, deck.detail.clone()), TextLayout::no_wrap()));
        let mut column = |width, value: Option<String>| {
            // An empty text would have the height of its default font.
            let mut cell = r.spawn((cell(width), Pickable::IGNORE));
            if let Some(value) = value {
                cell.with_child(text(f, value, 13.0, theme::text_body()));
            }
        };
        if kind == DeckKind::Pod {
            column(COLUMNS[0], deck.strength.and_then(|s| s.bracket).map(|b| b.to_string()));
        }
        column(COLUMNS[1], deck.chance.map(|p| format!("{:.0} %", 100.0 * p)));
    });
}

/// Keep the tabs' labels, the choices' marks and the search text current.
/// Writes only on a difference.
#[allow(clippy::type_complexity)]
pub(crate) fn refresh_deck_picker(
    picker: Res<DeckPicker>,
    fields: Res<MenuFields>,
    mut tab_texts: Query<(&SeatTabText, &mut Text), Without<SearchText>>,
    mut picks: Query<(Option<&SeatTab>, Option<&BestFirst>, &mut Pick), Or<(With<SeatTab>, With<BestFirst>)>>,
    mut rows: Query<(&Interaction, &DeckRow, &mut HoverTint, &mut BackgroundColor)>,
    mut search: Query<&mut Text, With<SearchText>>,
) {
    let Some(kind) = DeckKind::of(fields.format).filter(|_| picker.open) else { return };
    let choices = &fields.decks(kind).0;
    for (tab, mut text) in &mut tab_texts {
        let who = if tab.0 == 0 { "You".to_string() } else { format!("Bot {}", tab.0) };
        set_text(&mut text, format!("{who}: {}", choices[tab.0].at(kind).label(kind)));
    }
    for (tab, order, mut pick) in &mut picks {
        let on = tab.is_none_or(|t| t.0 == picker.seat) && order.is_none_or(|o| o.0 == picker.best_first);
        pick.set_if_neq(Pick(on));
    }
    let chosen = choices[picker.seat].at(kind);
    for (interaction, row, mut tint, mut bg) in &mut rows {
        let idle = if row.0 == chosen { button_selected_good_bg() } else { theme::FIELD_BG };
        if tint.idle != idle {
            *tint = HoverTint::new(idle);
            if *interaction == Interaction::None {
                *bg = BackgroundColor(idle);
            }
        }
    }
    for mut text in &mut search {
        set_text(&mut text, format!("Search: {}_", picker.query));
    }
}

/// Clicks: a tab selects its seat, a row gives the selected seat its deck,
/// Done closes.
#[allow(clippy::type_complexity)]
pub(crate) fn handle_deck_picker_clicks(
    tabs: Query<(&Interaction, &SeatTab), Changed<Interaction>>,
    orders: Query<(&Interaction, &BestFirst), Changed<Interaction>>,
    rows: Query<(&Interaction, &DeckRow), Changed<Interaction>>,
    done: Query<&Interaction, (Changed<Interaction>, With<DoneButton>)>,
    mut picker: ResMut<DeckPicker>,
    mut fields: ResMut<MenuFields>,
) {
    let Some(kind) = DeckKind::of(fields.format).filter(|_| picker.open) else { return };
    let pressed = |i: &Interaction| *i == Interaction::Pressed;
    if let Some((_, tab)) = tabs.iter().find(|(i, _)| pressed(i)) {
        picker.seat = tab.0;
    }
    if let Some((_, order)) = orders.iter().find(|(i, _)| pressed(i)) {
        picker.best_first = order.0;
    }
    if let Some((_, row)) = rows.iter().find(|(i, _)| pressed(i)) {
        fields.decks_mut(kind).0[picker.seat] = row.0.clone();
    }
    if done.iter().any(pressed) {
        picker.open = false;
    }
}

/// Typing edits the search; Backspace deletes; Esc or Enter closes.
pub(crate) fn deck_picker_keys(mut picker: ResMut<DeckPicker>, mut events: MessageReader<KeyboardInput>) {
    if !picker.open {
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        match &ev.logical_key {
            Key::Backspace => {
                picker.query.pop();
            }
            Key::Escape | Key::Enter => picker.open = false,
            Key::Space if picker.query.len() < MAX_QUERY => picker.query.push(' '),
            Key::Character(s) => {
                for ch in s.chars().filter(|c| !c.is_control()) {
                    if picker.query.len() < MAX_QUERY {
                        picker.query.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The menu button's label: your deck, then the bots' in brief —
/// "Sigarda (GW) vs random", "… vs 2 picked, 1 random".
pub(crate) fn decks_summary(fields: &MenuFields, kind: DeckKind) -> String {
    let choices: Vec<DeckChoice> =
        fields.decks(kind).0[..fields.seats_in(fields.format)].iter().map(|c| c.at(kind)).collect();
    let (you, bots) = choices.split_first().expect("a player");
    let picked = bots.iter().filter(|c| **c != DeckChoice::Random).count();
    let rest = match (picked, bots.len() - picked) {
        (0, _) => "random".to_string(),
        (1, 0) if bots.len() == 1 => bots[0].label(kind).to_string(),
        (k, 0) => format!("{k} picked"),
        (k, r) => format!("{k} picked, {r} random"),
    };
    // A saved deck's name can run long; the button sits in one menu row.
    let [you, rest] = [you.label(kind), &rest].map(|name| match name.char_indices().nth(MAX_LABEL) {
        Some((cut, _)) => format!("{}…", name[..cut].trim_end_matches([' ', ','])),
        None => name.to_string(),
    });
    format!("{you} vs {rest}")
}

/// Longest deck name the menu button spells out.
const MAX_LABEL: usize = 32;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::MatchFormat;
    use crabomination::format::CardPool;
    use crabomination::stock_decks::STOCK_DECKS;

    #[test]
    fn the_menu_label_sums_up_the_picks() {
        let mut fields = MenuFields { format: MatchFormat::Commander, pod_size: 4, ..Default::default() };
        let label = |fields: &MenuFields| decks_summary(fields, DeckKind::of(fields.format).unwrap());
        fields.pod_decks.0[0] = DeckChoice::Stock(0);
        assert_eq!(label(&fields), "Sigarda (GW) vs random");
        fields.pod_decks.0[1] = DeckChoice::Stock(1);
        assert_eq!(label(&fields), "Sigarda (GW) vs 1 picked, 2 random");
        fields.pod_decks.0[0] = DeckChoice::Random;
        fields.pod_size = 2;
        assert_eq!(label(&fields), "Random vs Judith (BR)");
        fields.pod_decks.0[0] = DeckChoice::Saved("Krark, the Thumbless + Rograkh, Son of Rohgahh".into());
        assert_eq!(label(&fields), "Krark, the Thumbless + Rograkh… vs Judith (BR)");
        // One that isn't of the pool any more is as good as none.
        let burn = STOCK_DECKS.iter().position(|d| d.pool == CardPool::Pauper).unwrap();
        fields.duel_decks.0[1] = DeckChoice::Stock(burn);
        fields.format = MatchFormat::Constructed(CardPool::Pauper);
        assert_eq!(label(&fields), format!("Random vs {}", STOCK_DECKS[burn].name));
        fields.format = MatchFormat::Constructed(CardPool::Standard);
        assert_eq!(label(&fields), "Random vs random");
    }

    #[test]
    fn the_strongest_come_first_if_asked() {
        let kind = DeckKind::Sixty(CardPool::Pauper);
        let picker = DeckPicker { seat: 1, ..default() };
        let strengths: Vec<Strength> = STOCK_DECKS.iter().map(|d| Strength::of(&[], &d.main)).collect();
        let rows = |best_first| listed(&DeckPicker { best_first, ..default() }, kind, Some(&strengths), 2);
        let of_pool = STOCK_DECKS.iter().filter(|d| d.pool == CardPool::Pauper).count();
        let (by_name, by_chance) = (rows(false), rows(true));
        assert_eq!((by_name.len(), by_chance.len()), (of_pool, of_pool));
        let chances: Vec<f32> = by_chance.iter().map(|r| r.strength.unwrap().score).collect();
        assert!(chances.is_sorted_by(|a, b| a >= b), "{chances:?}");
        assert!(listed(&picker, kind, None, 2).iter().all(|r| r.strength.is_none()));
        assert!(listed(&DeckPicker { query: "zzzz".into(), ..default() }, kind, None, 2).is_empty());
    }
}
