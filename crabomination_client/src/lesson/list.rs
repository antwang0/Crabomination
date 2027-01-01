//! The lessons to choose from (main menu → **Learn to Play**), and which of them
//! the player has been through ([`Taken`]).

use std::collections::BTreeSet;

use bevy::prelude::*;

use super::Kind;
use crate::colors::Tone;
use crate::deck_builder::ToBuild;
use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{self as ui, button, column, note, text, Look};

pub fn plugin(app: &mut App) {
    app.init_resource::<LessonsOpen>()
        .init_resource::<Taken>()
        .add_systems(Update, (press_list, sync_list).chain().run_if(in_state(AppState::Menu)))
        .add_systems(Update, press_next.run_if(in_state(AppState::InGame)));
}

const TAKEN_STORAGE_KEY: &str = "lessons_taken";

/// The lessons the player has won.
#[derive(Resource)]
pub struct Taken(BTreeSet<String>);

impl Default for Taken {
    fn default() -> Self {
        Taken(crate::storage::load_json(TAKEN_STORAGE_KEY).unwrap_or_default())
    }
}

/// What it is kept as.
fn name(kind: Kind) -> String {
    format!("{kind:?}").to_lowercase()
}

impl Taken {
    pub fn has(&self, kind: Kind) -> bool {
        self.0.contains(&name(kind))
    }

    pub fn add(&mut self, kind: Kind) {
        if self.0.insert(name(kind))
            && let Ok(kept) = serde_json::to_string(&self.0)
        {
            crate::storage::save(TAKEN_STORAGE_KEY, &kept);
        }
    }

    /// The first one left.
    fn next(&self) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| !self.has(*kind))
    }
}

#[derive(Resource, Default)]
pub struct LessonsOpen(pub bool);

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListButton {
    Open,
    Close,
    Take(Kind),
    /// Opening hands of the player's own deck, and whether to keep them.
    Hands,
}

#[derive(Component)]
pub struct LessonsRoot;

/// On the end screen of a lesson: the one after it.
#[derive(Component)]
pub struct NextLessonButton(pub Kind);

fn press_list(
    keyboard: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &ListButton), Changed<Interaction>>,
    mut open: ResMut<LessonsOpen>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
    mut to_build: ResMut<ToBuild>,
) {
    let pressed = buttons.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, button)| *button);
    let close = open.0 && keyboard.just_pressed(KeyCode::Escape);
    match pressed.or(close.then_some(ListButton::Close)) {
        Some(ListButton::Open) => open.0 = true,
        Some(ListButton::Close) => open.0 = false,
        Some(ListButton::Take(kind)) => {
            open.0 = false;
            take(kind, &mut pending, &mut next_state);
        }
        Some(ListButton::Hands) => {
            open.0 = false;
            *to_build = ToBuild::Hands;
            next_state.set(AppState::DeckBuilder);
        }
        None => {}
    }
}

fn press_next(
    buttons: Query<(&Interaction, &NextLessonButton), Changed<Interaction>>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if let Some((_, next)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) {
        take(next.0, &mut pending, &mut next_state);
    }
}

fn take(kind: Kind, pending: &mut PendingNetMode, next_state: &mut NextState<AppState>) {
    pending.0 = Some((NetMode::Lesson(kind), MatchFormat::default()));
    next_state.set(AppState::InGame);
}

fn sync_list(
    mut commands: Commands,
    open: Res<LessonsOpen>,
    taken: Res<Taken>,
    fonts: Res<UiFonts>,
    existing: Query<Entity, With<LessonsRoot>>,
) {
    if open.0 != existing.is_empty() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !open.0 {
        return;
    }
    let f = &*fonts;
    let next = taken.next();
    let backdrop = (
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(theme::OVERLAY_BG_HEAVY),
        LessonsRoot,
        GlobalZIndex(theme::layer::TOP_PROMPT),
    );
    commands.spawn(backdrop).with_children(|root| {
        let panel = Node {
            padding: UiRect::all(Val::Px(20.0)),
            width: Val::Px(660.0),
            max_width: Val::Percent(94.0),
            max_height: Val::Percent(94.0),
            border_radius: BorderRadius::all(theme::RADIUS_PANEL),
            ..column(12.0)
        };
        root.spawn((panel, BackgroundColor(theme::panel_bg()))).with_children(|p| {
            p.spawn(column(4.0)).with_children(|c| {
                c.spawn(ui::heading(f, "Learn to Play", 20.0));
                c.spawn(note(f, "Short games that tell you what to do next, and why."));
            });
            let list = Node { overflow: Overflow::scroll_y(), ..column(6.0) };
            p.spawn((list, bevy::ui_widgets::ScrollArea)).with_children(|list| {
                for (i, kind) in Kind::ALL.into_iter().enumerate() {
                    lesson_row(list, f, i + 1, kind, taken.has(kind), next == Some(kind));
                }
            });
            // Bots play in the background there, which a browser has no thread for.
            if cfg!(not(target_arch = "wasm32")) {
                let row = Node { flex_shrink: 0.0, align_items: AlignItems::Center, ..ui::row(14.0) };
                p.spawn(row).with_children(|r| {
                    r.spawn(Node { flex_grow: 1.0, flex_shrink: 1.0, ..column(2.0) }).with_children(|c| {
                        c.spawn(text(f, "Keep or mulligan?", 16.0, theme::TEXT_PRIMARY));
                        let about = "Opening hands of your own deck. Bots play each on both ways, and tell which wins more.";
                        c.spawn(note(f, about));
                    });
                    button(r, f, "Practise", Look::Plain, ListButton::Hands);
                });
            }
            let foot = Node { justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() };
            p.spawn(foot).with_children(|r| {
                button(r, f, "Close (Esc)", Look::Plain, ListButton::Close);
            });
        });
    });
}

fn lesson_row(list: &mut ChildSpawnerCommands, f: &UiFonts, number: usize, kind: Kind, taken: bool, next: bool) {
    let fill = if next { theme::BUTTON_INFO_BG } else { theme::BUTTON_NEUTRAL_BG };
    let row = Node {
        padding: UiRect::axes(Val::Px(14.0), Val::Px(11.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        flex_shrink: 0.0,
        ..ui::row(14.0)
    };
    list.spawn((Button, row, BackgroundColor(fill), HoverTint::new(fill), ListButton::Take(kind))).with_children(|b| {
        let disc = Node {
            width: Val::Px(28.0),
            height: Val::Px(28.0),
            flex_shrink: 0.0,
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(14.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        };
        let good = Tone::AccentGood.color();
        let (inside, edge) = if taken { (good, good) } else { (Color::NONE, theme::text_secondary()) };
        b.spawn((disc, BackgroundColor(inside), BorderColor::all(edge), Pickable::IGNORE)).with_children(|m| {
            let mark = if taken { "✓".to_string() } else { number.to_string() };
            m.spawn(text(f, mark, 15.0, theme::TEXT_PRIMARY));
        });
        b.spawn((Node { flex_shrink: 1.0, ..column(2.0) }, Pickable::IGNORE)).with_children(|c| {
            c.spawn(text(f, kind.title(), 16.0, theme::TEXT_PRIMARY));
            c.spawn(text(f, kind.about(), 13.0, if next { theme::TEXT_PRIMARY } else { theme::text_secondary() }));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They come one after the other, and the first that is left is the one to take.
    #[test]
    fn lessons_are_ticked_off() {
        let mut taken = Taken(BTreeSet::new());
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(taken.next(), Some(kind));
            assert_eq!(kind.next(), Kind::ALL.get(i + 1).copied());
            assert_eq!(Kind::by_name(&name(kind)), Some(kind));
            taken.0.insert(name(kind));
        }
        assert_eq!(taken.next(), None);
    }
}
