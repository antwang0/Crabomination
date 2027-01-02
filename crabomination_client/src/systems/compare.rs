//! "Your best moves": what there is to do now, the best three beside each other, with
//! the chances after each and what the others then most likely do
//! (`crabomination::server::options`).
//!
//! Hint names one move. Asked again while that stands (its key or button a second time),
//! this shows what it was chosen over. It goes with the position it is about.

use bevy::prelude::*;
use crabomination::net::{ClientMsg, ClientView, OptionView};

use crate::game::CardNames;
use crate::keybinds::{Action, Keybinds, key_text};
use crate::net_plugin::{CurrentView, NetOutbox, ServerLink};
use crate::systems::game_ui::InGameRoot;
use crate::systems::hint_button::{HintButton, Position, SuggestedMove, position};
use crate::systems::ui_card_hover::UiCardHover;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

#[derive(Resource, Default)]
pub struct Moves {
    /// The position it was asked in; `None`: it isn't shown.
    asked_in: Option<Position>,
    options: Vec<OptionView>,
    /// There is no more to come.
    done: bool,
    note: String,
}

impl Moves {
    /// Fold in what the match has found so far.
    pub fn receive(&mut self, options: Vec<OptionView>, done: bool, note: String) {
        if self.asked_in.is_some() {
            (self.options, self.done, self.note) = (options, done, note);
        }
    }

    fn ask(&mut self, cv: &ClientView) {
        *self = Moves { asked_in: Some(position(cv)), ..default() };
    }

    pub(crate) fn is_open(&self) -> bool {
        self.asked_in.is_some()
    }

    fn close(&mut self) {
        *self = Moves::default();
    }
}

#[derive(Component)]
pub struct MovesPanel;

#[derive(Component)]
pub struct CloseMoves;

/// A second press on Hint opens it, and the next closes it. Ahead of
/// `hint_button::request_hint`, which has the first.
pub fn ask_for_moves(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    button: Query<&Interaction, (Changed<Interaction>, With<HintButton>)>,
    close: Query<&Interaction, (Changed<Interaction>, With<CloseMoves>)>,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
    mut hint: ResMut<SuggestedMove>,
    mut recap: ResMut<crate::systems::recap::Recap>,
    mut moves: ResMut<Moves>,
) {
    let Some(cv) = view.0.as_ref() else { return };
    if moves.asked_in.as_ref().is_some_and(|asked| *asked != position(cv)) {
        moves.close();
    }
    if close.iter().any(|i| *i == Interaction::Pressed) {
        moves.close();
        return;
    }
    let key = !text_input.typing() && binds.just_pressed(&keyboard, Action::Hint);
    if !key && !button.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    if moves.is_open() {
        hint.seen = true;
        moves.close();
    } else if let Some(outbox) = outbox.filter(|_| hint.stands(cv) && link.speaks(13)) {
        outbox.submit_msg(ClientMsg::CompareOptions);
        hint.seen = true;
        // They would be in each other's place.
        recap.close();
        moves.ask(cv);
    }
}

fn percent(win: f32) -> String {
    format!("{:.0}%", win.clamp(0.0, 1.0) * 100.0)
}

pub fn sync_moves(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    names: Res<CardNames>,
    moves: Res<Moves>,
    panel: Query<Entity, With<MovesPanel>>,
) {
    if !moves.is_changed() {
        return;
    }
    panel.iter().for_each(|e| commands.entity(e).despawn());
    if !moves.is_open() {
        return;
    }
    let node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(120.0),
        right: Val::Px(10.0),
        width: Val::Px(320.0),
        padding: UiRect::all(Val::Px(8.0)),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(6.0),
        overflow: Overflow::clip(),
        ..default()
    };
    let shown = (BackgroundColor(theme::hud_bg()), MovesPanel, crate::systems::recap::OverTheLog, InGameRoot);
    commands.spawn((node, shown)).with_children(|p| {
        let word = |text: String, size: f32, color: Color| (Text::new(text), fonts.tf(size), TextColor(color), Pickable::IGNORE);
        p.spawn((Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }, Pickable::IGNORE))
            .with_children(|head| {
                head.spawn(word("Your best moves".into(), 13.0, theme::ACCENT_GOLD));
                let bg = theme::BUTTON_NEUTRAL_BG;
                head.spawn((
                    Node { padding: UiRect::horizontal(Val::Px(7.0)), ..crate::systems::game_ui::action_node(20.0) },
                    BackgroundColor(bg),
                    HoverTint::new(bg),
                    Button,
                    CloseMoves,
                ))
                .with_child((key_text(Action::Hint, "Close ({})"), fonts.tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
            });
        for (i, one) in moves.options.iter().enumerate() {
            spawn_move(p, &fonts, &names, i, one, moves.done, "what Hint says");
        }
        let foot = match (moves.options.is_empty(), moves.done) {
            (true, true) if moves.note.is_empty() => "There is nothing to compare".to_string(),
            (true, true) => {
                let mut note = moves.note.clone();
                note[..1].make_ascii_uppercase();
                note
            }
            (true, false) => "Trying what you could do...".to_string(),
            (false, false) => "Still playing them on...".to_string(),
            (false, true) => "Each was played on many times, over the same cards.".to_string(),
        };
        p.spawn(word(foot, 11.0, theme::text_muted()));
    });
}

/// A move among others, the `i`th best of them. `hint`: what is said of the one that is
/// [`OptionView::hint`].
pub(crate) fn spawn_move(
    p: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    names: &CardNames,
    i: usize,
    one: &OptionView,
    done: bool,
    hint: &str,
) {
    let word = |text: String, size: f32, color: Color| (Text::new(text), fonts.tf(size), TextColor(color), Pickable::IGNORE);
    let bg = theme::BUTTON_NEUTRAL_BG;
    let mut row = p.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(if i == 0 { theme::ACCENT_GOLD } else { Color::NONE }),
    ));
    // A click rings the card on the table, and hovering shows it.
    if let Some((id, name)) = one.card.and_then(|id| Some((id, names.by_id.get(&id)?))) {
        row.insert((Button, HoverTint::new(bg), UiCardHover::card(name, Some(id)), crate::systems::log_links::PingsCard));
    }
    row.with_children(|row| {
        row.spawn((Node { justify_content: JustifyContent::SpaceBetween, column_gap: Val::Px(8.0), ..default() }, Pickable::IGNORE))
            .with_children(|line| {
                let mut label = one.label.clone();
                // A name may begin it, with more than one byte to its first letter.
                if let Some(first) = label.chars().next().filter(char::is_ascii_lowercase) {
                    label.replace_range(..1, &first.to_ascii_uppercase().to_string());
                }
                line.spawn((Node { flex_shrink: 1.0, min_width: Val::Px(0.0), ..default() }, Pickable::IGNORE))
                    .with_child(word(label, 13.0, theme::TEXT_PRIMARY));
                line.spawn((Node { flex_shrink: 0.0, ..default() }, Pickable::IGNORE)).with_child((
                    Text::new(percent(one.win)),
                    fonts.number(14.0),
                    TextColor(theme::TEXT_PRIMARY),
                    Pickable::IGNORE,
                ));
            });
        let about = [(one.hint, hint), (done && one.close && i > 0, "as good as the first")];
        let about: Vec<&str> = about.into_iter().filter_map(|(is, said)| is.then_some(said)).collect();
        row.spawn((Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() }, Pickable::IGNORE)).with_children(|line| {
            let bar = Node { height: Val::Px(5.0), flex_grow: 1.0, border_radius: BorderRadius::all(Val::Px(2.0)), ..default() };
            line.spawn((bar, BackgroundColor(theme::PANEL_BG_SUNKEN), Pickable::IGNORE)).with_child((
                Node {
                    height: Val::Percent(100.0),
                    width: Val::Percent(one.win.clamp(0.0, 1.0) * 100.0),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(if one.close { theme::ACCENT_GOLD } else { theme::ACCENT_BLUE }),
                Pickable::IGNORE,
            ));
            if !about.is_empty() {
                line.spawn((Node { flex_shrink: 0.0, ..default() }, Pickable::IGNORE))
                    .with_child(word(about.join(", "), 11.0, theme::ACCENT_GOLD));
            }
        });
        for line in &one.then {
            row.spawn(word(line.clone(), 12.0, theme::text_body()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;
    use crabomination::game::{GameAction, GameState};

    fn option(label: &str) -> OptionView {
        OptionView { label: label.into(), card: None, win: 0.5, close: true, hint: false, then: vec![] }
    }

    /// Moves are about one position: they go as the game moves on, and what comes too
    /// late for them isn't shown.
    #[test]
    fn they_go_with_the_position() {
        let mut state: GameState = crabomination::demo::build_demo_state();
        let forest = state.add_card_to_hand(0, catalog::forest());
        state.step = crabomination::game::TurnStep::PreCombatMain;
        state.active_player_idx = 0;
        state.priority.player_with_priority = 0;
        let before = crabomination::server::view::project(&state, 0);
        let mut moves = Moves::default();
        moves.receive(vec![option("play Forest")], false, String::new());
        assert!(!moves.is_open() && moves.options.is_empty(), "nobody asked");
        moves.ask(&before);
        moves.receive(vec![option("play Forest"), option("play nothing more")], true, String::new());
        assert!(moves.is_open() && moves.done);
        assert_eq!(moves.asked_in, Some(position(&before)));
        state.perform_action(GameAction::PlayLand(forest)).unwrap();
        assert_ne!(moves.asked_in, Some(position(&crabomination::server::view::project(&state, 0))));
        assert_eq!([0.0, 0.546, 1.2].map(percent), ["0%", "55%", "100%"]);
    }
}
