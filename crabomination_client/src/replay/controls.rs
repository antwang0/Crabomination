//! The replay's controls, in the control column where a player has the turn
//! buttons, and its keys.
//!
//! The strip in the middle is the whole game: a click or a drag goes there.
//! Its bars are the viewer's chances as the value net reads them (a duel it
//! knows), up from the middle while they are ahead and down while behind, and
//! the marks along the bottom are the turns.
//!
//! With every hand open, the other seats' are listed in the corner
//! ([`sync_open_hands`]): on the table a hand across from the viewer is a
//! stack, which says how many cards and no more.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use crabomination::card::CardId;
use crabomination::net::HandCardView;

use super::player::{Leave, Move, Replay, leave, replaying};
use super::Back;
use crate::menu::{AppState, PendingLobbyServer, PendingNetMode};
use crate::net_plugin::CurrentView;
use crate::systems::game_ui::{InGameRoot, player_name, table_awareness::seat_color};
use crate::systems::hover_tip::HoverTip;
use crate::systems::ui_card_hover::{PreviewAnchor, UiCardHover};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, button_with, column, note, row, set_text, text, with_node};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            fill_panel,
            (press_keys.run_if(not(crate::systems::input_guard::text_input_active)), press_buttons, drag_strip),
            (draw_panel, sync_open_hands),
        )
            .chain()
            .run_if(in_state(AppState::InGame))
            .run_if(replaying),
    );
}

/// The panel's place in the control column.
#[derive(Component)]
pub struct ReplayPanel;

/// Fill the control column's place for the controls, hidden until there is a
/// replay to control.
pub fn spawn_replay_panel(column: &mut ChildSpawnerCommands) {
    column.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            padding: UiRect::all(Val::Px(6.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            display: Display::None,
            ..default()
        },
        BackgroundColor(theme::hud_bg()),
        ReplayPanel,
    ));
}

/// The strip's size, in UI px, and a bar's with the gap after it.
const STRIP: Vec2 = Vec2::new(crate::systems::game_ui::COLUMN_WIDTH - 12.0, 40.0);
const BAR: f32 = 3.0;
/// Room under the bars for the turns' marks.
const MARKS: f32 = 6.0;

/// Ahead and behind: apart for every kind of colour vision, and the bars
/// point different ways besides.
const AHEAD: Color = Color::srgb(0.29, 0.565, 0.851);
const BEHIND: Color = Color::srgb(0.851, 0.51, 0.169);

#[derive(Component)]
struct Strip;

/// Where on the strip the replay is.
#[derive(Component)]
struct Head;

/// A text that says how the replay stands.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Says {
    Turn,
    Play,
    Speed,
    Hands,
    /// Why there is no more of it.
    End,
}

/// Shown while there is something to play on from.
#[derive(Component)]
struct PlayOnButton;

fn fill_panel(
    mut commands: Commands,
    replay: Res<Replay>,
    fonts: Res<UiFonts>,
    mut panels: Query<(Entity, &mut Node), (With<ReplayPanel>, Without<Children>)>,
) {
    let f = &*fonts;
    for (panel, mut node) in &mut panels {
        node.display = Display::Flex;
        commands.entity(panel).with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..row(6.0) }).with_children(|r| {
                r.spawn(text(f, "Replay", 13.0, theme::ACCENT_GOLD));
                r.spawn((note(f, ""), Says::Turn));
            });
            spawn_strip(p, &replay);
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..row(2.0) }).with_children(|r| {
                small(r, f, "⏮", 12.0, Move::LastTurn, "Start of the turn, then the turn before (Shift+←)");
                small(r, f, "‹", 17.0, Move::Step(-1), "A step back (←)");
                small(r, f, "", 12.0, Move::Play, "Play or pause (Space)");
                small(r, f, "›", 17.0, Move::Step(1), "A step on (→)");
                small(r, f, "⏭", 12.0, Move::NextTurn, "Next turn (Shift+→)");
            });
            p.spawn(row(4.0)).with_children(|r| {
                wide(r, f, "", Move::Speed, "How fast it plays", Says::Speed);
                if replay.film.shows_hands() {
                    wide(r, f, "", Move::Hands, "Every hand lies open, or only yours (H)", Says::Hands);
                }
            });
            if !replay.turning_points.is_empty() {
                p.spawn(note(f, "Turning points"));
                p.spawn(column(3.0)).with_children(|c| {
                    for &at in &replay.turning_points {
                        let (before, moment) = (&replay.film.moments[at - 1], &replay.film.moments[at]);
                        let percent = |win: Option<f32>| (win.unwrap_or_default() * 100.0).round();
                        let label = format!("Turn {}: {} → {} %", moment.turn, percent(before.win), percent(moment.win));
                        // The moment before, so that a step on shows it happen.
                        let button = small(c, f, &label, 12.0, Move::To(at - 1), &happened(moment));
                        with_node(button, |mut n| {
                            n.justify_content = JustifyContent::FlexStart;
                            n.height = Val::Px(21.0);
                        });
                    }
                });
            }
            let label = if matches!(replay.back, Back::Table(_)) { "Back to Table" } else { "Close Replay" };
            button_with(p, f, label, Look::Plain, Leave::Close, ());
            // Last, as neither is always there: nothing is to move up under
            // the pointer.
            let tip = HoverTip::new("Play the rest yourself, against bots");
            button_with(p, f, "Play From Here", Look::Primary, (Leave::PlayOn, PlayOnButton, tip), ());
            let tip = HoverTip::new("Change the board as you like, and play it or send it as a puzzle");
            button_with(p, f, "Make a Puzzle", Look::Plain, (Leave::SetUp, PlayOnButton, tip), ());
            p.spawn((note(f, ""), Says::End, Node { max_width: Val::Px(STRIP.x), display: Display::None, ..default() }));
        });
    }
}

/// The last thing to happen in a moment, for a tip.
fn happened(moment: &super::film::Moment) -> String {
    use crate::systems::game_ui::LogLine;
    let last = moment.lines.iter().rev().find_map(|line| match line {
        LogLine::Event { text, .. } => Some(text.as_str()),
        LogLine::Turn(_) => None,
    });
    last.unwrap_or("Your chances fell here").to_string()
}

/// A button as narrow as five to the strip.
fn small<'a>(
    parent: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    label: &str,
    size: f32,
    to_do: Move,
    tip: &str,
) -> bevy::ecs::system::EntityCommands<'a> {
    let says = (to_do == Move::Play).then_some(Says::Play);
    let mut button = parent.spawn((
        Button,
        Node {
            min_width: Val::Px(28.0),
            height: Val::Px(24.0),
            padding: UiRect::horizontal(Val::Px(6.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..default()
        },
        BackgroundColor(theme::BUTTON_NEUTRAL_BG),
        HoverTint::new(theme::BUTTON_NEUTRAL_BG),
        HoverTip::new(tip),
        to_do,
    ));
    button.with_children(|b| {
        let mut label = b.spawn((text(f, label, size, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
        if let Some(says) = says {
            label.insert(says);
        }
    });
    button
}

/// One of two to a row.
fn wide(parent: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, to_do: Move, tip: &str, says: Says) {
    let button = button_with(parent, f, label, Look::Faint, (to_do, HoverTip::new(tip)), says);
    with_node(button, |mut n| {
        n.flex_grow = 1.0;
        n.padding = UiRect::axes(Val::Px(6.0), Val::Px(4.0));
    });
}

fn spawn_strip(parent: &mut ChildSpawnerCommands, replay: &Replay) {
    let film = &replay.film;
    let block = |left: f32, top: f32, width: f32, height: f32, color: Color| {
        let node = Node {
            position_type: PositionType::Absolute,
            left: Val::Px(left),
            top: Val::Px(top),
            width: Val::Px(width),
            height: Val::Px(height),
            ..default()
        };
        (node, BackgroundColor(color), Pickable::IGNORE)
    };
    let plot = STRIP.y - MARKS;
    let middle = plot / 2.0;
    parent
        .spawn((
            Button,
            Strip,
            HoverTip::new(""),
            Node {
                width: Val::Px(STRIP.x),
                height: Val::Px(STRIP.y),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(theme::FIELD_BG),
        ))
        .with_children(|s| {
            let bars = (STRIP.x / BAR) as usize;
            let mut rated = false;
            for bar in 0..bars {
                let x = bar as f32 * BAR;
                let Some(win) = film.moments[moment_at((x + BAR / 2.0) / STRIP.x, film.last())].win else { continue };
                rated = true;
                let height = ((win - 0.5).abs() * plot).max(1.0);
                let (top, color) = if win >= 0.5 { (middle - height, AHEAD) } else { (middle, BEHIND) };
                s.spawn(block(x, top, BAR - 1.0, height, color));
            }
            if rated {
                s.spawn(block(0.0, middle, STRIP.x, 1.0, theme::text_muted()));
            }
            // Every turn of a long game would run together.
            let turns: Vec<usize> = film.turns().collect();
            for &turn in turns.iter().step_by(turns.len() / 30 + 1) {
                s.spawn(block(place(turn, film.last()), STRIP.y - 4.0, 1.0, 4.0, theme::text_secondary()));
            }
            s.spawn((block(0.0, 0.0, 2.0, STRIP.y, theme::ACCENT_GOLD), Head));
        });
}

/// How far along the strip moment `at` is, and the moment that far along.
fn place(at: usize, last: usize) -> f32 {
    at as f32 / last.max(1) as f32 * (STRIP.x - 2.0)
}

fn moment_at(along: f32, last: usize) -> usize {
    (along.clamp(0.0, 1.0) * last as f32).round() as usize
}

fn press_keys(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<crate::systems::quality::SettingsOpen>,
    time: Res<Time>,
    mut held: Local<f32>,
    mut replay: ResMut<Replay>,
) {
    if settings.0 {
        return;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mut steps = |key: KeyCode| {
        // Held, it goes on stepping.
        if keys.just_pressed(key) {
            *held = -0.25;
            true
        } else if keys.pressed(key) {
            *held += time.delta_secs();
            let again = *held >= 0.12;
            if again {
                *held = 0.0;
            }
            again
        } else {
            false
        }
    };
    let to_do = if keys.just_pressed(KeyCode::Space) {
        Move::Play
    } else if steps(KeyCode::ArrowRight) {
        if shift { Move::NextTurn } else { Move::Step(1) }
    } else if steps(KeyCode::ArrowLeft) {
        if shift { Move::LastTurn } else { Move::Step(-1) }
    } else if keys.just_pressed(KeyCode::Home) {
        Move::To(0)
    } else if keys.just_pressed(KeyCode::End) {
        Move::To(usize::MAX)
    } else if keys.just_pressed(KeyCode::KeyH) {
        Move::Hands
    } else {
        return;
    };
    replay.apply(to_do);
}

fn press_buttons(
    mut commands: Commands,
    moves: Query<(&Interaction, &Move), Changed<Interaction>>,
    leaves: Query<(&Interaction, &Leave), Changed<Interaction>>,
    mut replay: ResMut<Replay>,
    mut pending: ResMut<PendingNetMode>,
    mut lobby: ResMut<PendingLobbyServer>,
    mut next: ResMut<NextState<AppState>>,
) {
    for (_, to_do) in moves.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        replay.apply(*to_do);
        // To look at what happened there.
        if matches!(to_do, Move::To(_)) {
            replay.playing = false;
        }
    }
    if let Some((_, how)) = leaves.iter().find(|(i, _)| **i == Interaction::Pressed) {
        leave(*how, &replay, &mut commands, &mut pending, &mut lobby, &mut next);
    }
}

/// A click on the strip goes there, and so does a drag that began on it. Its
/// tip says what is under the pointer.
fn drag_strip(
    mut strips: Query<(&ComputedNode, &UiGlobalTransform, &Interaction, &mut HoverTip), With<Strip>>,
    windows: Query<&Window>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut dragging: Local<bool>,
    mut replay: ResMut<Replay>,
) {
    let (Ok((node, at, interaction, mut tip)), Ok(window)) = (strips.single_mut(), windows.single()) else { return };
    if !mouse.pressed(MouseButton::Left) {
        *dragging = false;
    } else if mouse.just_pressed(MouseButton::Left) {
        *dragging = *interaction != Interaction::None;
    }
    // Physical, like the strip's layout.
    let Some(cursor) = window.physical_cursor_position() else { return };
    if !*dragging && *interaction == Interaction::None {
        return;
    }
    let along = (cursor.x - at.translation.x) / node.size().x.max(1.0) + 0.5;
    let there = moment_at(along, replay.film.last());
    let moment = &replay.film.moments[there];
    let says = match moment.win {
        Some(win) => format!("Turn {} · {} % to win", moment.turn, (win * 100.0).round()),
        None => format!("Turn {}", moment.turn),
    };
    if tip.0 != says {
        tip.0 = says;
    }
    if *dragging && replay.at != there {
        replay.apply(Move::To(there));
        replay.playing = false;
    }
}

/// Keep the panel's words and the strip's head with the replay.
fn draw_panel(
    replay: Res<Replay>,
    mut texts: Query<(&mut Text, &Says, &mut Node), Without<Head>>,
    mut heads: Query<&mut Node, With<Head>>,
    mut play_on: Query<&mut Node, (With<PlayOnButton>, Without<Head>, Without<Says>)>,
    added: Query<(), Added<Head>>,
) {
    if !replay.is_changed() && added.is_empty() {
        return;
    }
    let (film, at) = (&replay.film, replay.at);
    for (mut said, says, mut node) in &mut texts {
        match says {
            Says::Turn => {
                let turn = |at: usize| film.moments[at].turn;
                set_text(&mut said, format!("Turn {} of {}", turn(at), turn(film.last())));
            }
            Says::Play => set_text(&mut said, if replay.playing { "⏸" } else { "▶" }),
            Says::Speed => set_text(&mut said, format!("{}×", replay.speed)),
            Says::Hands => set_text(&mut said, if replay.hands { "Hide Hands" } else { "Show Hands" }),
            Says::End => {
                let stops = film.cut && at == film.last();
                set_text(&mut said, "The rest was played in another version and can't be shown.");
                crate::ui_kit::show(&mut node, stops);
            }
        }
    }
    for mut node in &mut heads {
        let left = Val::Px(place(at, film.last()));
        if node.left != left {
            node.left = left;
        }
    }
    for mut node in &mut play_on {
        crate::ui_kit::show(&mut node, film.state(at).is_some());
    }
}

/// The hands [`sync_open_hands`] shows, by the cards in them.
#[derive(Component, PartialEq)]
pub struct OpenHands(Vec<(usize, Vec<CardId>)>);

/// List the other seats' hands while they lie open, each card with its
/// picture beside the list when the pointer is on it.
fn sync_open_hands(
    mut commands: Commands,
    replay: Res<Replay>,
    view: Res<CurrentView>,
    fonts: Res<UiFonts>,
    shown: Query<(Entity, &OpenHands)>,
) {
    if !view.is_changed() {
        return;
    }
    let Some(cv) = &view.0 else { return };
    let others = || cv.players.iter().filter(|p| p.seat != cv.your_seat && !p.eliminated);
    let hands = OpenHands(others().map(|p| (p.seat, p.hand.iter().map(HandCardView::id).collect())).collect());
    if shown.iter().any(|(_, there)| replay.hands && *there == hands) {
        return;
    }
    shown.iter().for_each(|(e, _)| commands.entity(e).despawn());
    if !replay.hands {
        return;
    }
    let f = &*fonts;
    let node = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(10.0),
        top: Val::Px(crate::systems::game_ui::UNDER_TURN_PANEL),
        width: Val::Px(280.0),
        padding: UiRect::all(Val::Px(8.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..column(6.0)
    };
    let panel = (node, BackgroundColor(theme::PANEL_BG_SUNKEN), GlobalZIndex(theme::layer::HUD), InGameRoot, PreviewAnchor);
    commands.spawn((panel, hands)).with_children(|list| {
        for p in others() {
            list.spawn(column(3.0)).with_children(|c| {
                c.spawn(text(f, format!("{}'s hand", player_name(cv, p.seat)), 13.0, seat_color(p.seat)));
                if p.hand.is_empty() {
                    c.spawn(note(f, "Empty"));
                }
                c.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(3.0), ..row(3.0) }).with_children(|r| {
                    for card in &p.hand {
                        let HandCardView::Known(card) = card else { continue };
                        let node = Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        };
                        r.spawn((
                            node,
                            BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                            Interaction::default(),
                            UiCardHover::card(&card.name, Some(card.id)),
                        ))
                        .with_child(text(f, &card.name, 12.0, theme::TEXT_PRIMARY));
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::film::tests::a_game;

    /// Everything there is to build: the panel with its turning points and,
    /// once they lie open, the other hands.
    #[test]
    fn the_panels_say_how_the_replay_stands() {
        let mut film = a_game();
        for (moment, win) in film.moments.iter_mut().zip([0.5, 0.6, 0.3, 0.29]) {
            moment.win = Some(win);
        }
        let last = film.last();
        let [now, falls, turns] = [1, 2, last].map(|at| film.moments[at].turn);
        let mut app = App::new();
        app.insert_resource(UiFonts::default())
            .init_resource::<CurrentView>()
            .insert_resource(Replay::new(film, Back::Menu))
            .add_systems(Update, (fill_panel, draw_panel, sync_open_hands).chain());
        app.world_mut().commands().spawn(Node::default()).with_children(spawn_replay_panel);
        app.world_mut().flush();
        let mut at = |at: usize, hands: bool| {
            let mut replay = app.world_mut().resource_mut::<Replay>();
            (replay.at, replay.hands) = (at, hands);
            let view = replay.film.view(at, hands);
            let theirs = view.players[1].hand.len();
            app.world_mut().resource_mut::<CurrentView>().0 = Some(view);
            app.update();
            let world = app.world_mut();
            let texts: Vec<String> = world.query::<&Text>().iter(world).map(|t| t.0.clone()).collect();
            let listed = world.query::<&UiCardHover>().iter(world).count();
            let can_play_on = world.query_filtered::<&Node, With<PlayOnButton>>().iter(world).next().unwrap().display;
            (texts, (listed, theirs), can_play_on)
        };
        let (texts, (listed, theirs), can_play_on) = at(1, false);
        let (now, falls) = (format!("Turn {now} of {turns}"), format!("Turn {falls}: 60 → 30 %"));
        for says in [&now, &falls, "Show Hands", "1×", "⏸", "Close Replay"] {
            assert!(texts.iter().any(|t| t == says), "{says}: {texts:?}");
        }
        assert_eq!((listed, can_play_on), (0, Display::Flex));
        assert!(theirs > 0);
        let (texts, (listed, theirs), _) = at(1, true);
        assert!(texts.iter().any(|t| t == "Hide Hands"));
        assert_eq!(listed, theirs, "every card of theirs");
        let (texts, _, can_play_on) = at(last, false);
        assert!(texts.contains(&format!("Turn {turns} of {turns}")));
        assert_eq!(can_play_on, Display::None, "the game is over");
    }

    #[test]
    fn the_strip_runs_from_the_first_moment_to_the_last() {
        assert_eq!((moment_at(-0.2, 40), moment_at(0.5, 40), moment_at(1.3, 40)), (0, 20, 40));
        assert_eq!((place(0, 40), place(40, 40)), (0.0, STRIP.x - 2.0));
        assert_eq!(place(0, 0), 0.0, "a film of one moment");
        for at in 0..=40 {
            assert_eq!(moment_at(place(at, 40) / (STRIP.x - 2.0), 40), at);
        }
    }
}
