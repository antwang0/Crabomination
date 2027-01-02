//! "Repeat That": a loop that was played through once is done again as often as its
//! player says (`crabomination::server::loops`).
//!
//! The match notices that somebody is back where they were with something to show for it
//! ([`LoopNews::Offer`]), and a button comes up over Pass. It opens [`RepeatPanel`]: what
//! a round is, what it brings, and how many of them. Other people at the table are asked
//! first, with the take-back's banner (`systems::takeback`). While it goes on a banner
//! counts, with a Stop for the one whose loop it is, and the log says what came of it.
//! Undo takes the whole of it back.

use bevy::prelude::*;
use crabomination::net::{ClientMsg, LoopNews, LoopView};

use crate::game::GameLog;
use crate::net_plugin::{CurrentView, NetOutbox};
use crate::systems::esc::{EscFocus, EscSurface};
use crate::systems::game_ui::InGameRoot;
use crate::systems::game_ui::table_awareness::seat_label;
use crate::systems::modal_keys::StartHere;
use crate::systems::takeback::{Asked, Takeback};
use crate::systems::top_banners::{Rank, TopBanner};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{self as ui, body, button, column, note, text, Look};

/// How often is offered first.
const AT_FIRST: u32 = 10;

#[derive(Resource)]
pub struct Loops {
    /// What this player could repeat now.
    offer: Option<LoopView>,
    /// They are choosing how often.
    pub open: bool,
    times: u32,
    /// `(whose, how often by now, how often in all)`.
    going: Option<(usize, u32, u32)>,
}

impl Default for Loops {
    fn default() -> Self {
        Loops { offer: None, open: false, times: AT_FIRST, going: None }
    }
}

impl Loops {
    /// What the match says of them, at `now`.
    pub(crate) fn hear(&mut self, news: LoopNews, takeback: &mut Takeback, view: &CurrentView, log: &mut GameLog, now: f64) {
        match news {
            LoopNews::Offer(offer) => {
                self.open &= offer.is_some();
                self.offer = offer;
            }
            LoopNews::Asked { by, times, what, seconds, waiting } => {
                self.open = false;
                let deadline = now + f64::from(seconds);
                let label = format!("repeat a loop {}", so_often(times));
                let repeat = Some((times, what));
                takeback.ask(Asked { by, label, saw: vec![], waiting, deadline, answered: false, repeat }, view, log);
            }
            LoopNews::Going { by, done, times } => {
                takeback.asked = None;
                (self.open, self.going) = (false, Some((by, done, times)));
            }
            LoopNews::Over { said, .. } => {
                takeback.asked = None;
                self.going = None;
                log.push_colored(format!("↻ {said}"), theme::TEXT_INFO);
            }
        }
    }

    /// The game goes round by itself: nobody can do anything.
    pub(crate) fn is_going(&self) -> bool {
        self.going.is_some()
    }
}

/// "once", "20 times".
pub(crate) fn so_often(times: u32) -> String {
    if times == 1 { "once".into() } else { format!("{times} times") }
}

/// In the action column, while there is something to repeat.
#[derive(Component)]
pub struct RepeatButton;

/// Where it is said how often.
#[derive(Component)]
pub struct RepeatPanel;

/// Another number of times.
#[derive(Component, Clone, Copy)]
pub struct Times(u32);

#[derive(Component)]
pub struct RepeatIt;

#[derive(Component)]
pub struct CloseRepeat;

/// The count, while it goes on.
#[derive(Component)]
pub struct GoingBanner;

#[derive(Component)]
pub struct GoingText;

#[derive(Component)]
pub struct StopLoop;

pub fn press(
    esc: Res<EscFocus>,
    offers: Query<&Interaction, (Changed<Interaction>, With<RepeatButton>)>,
    times: Query<(&Interaction, &Times), Changed<Interaction>>,
    go: Query<&Interaction, (Changed<Interaction>, With<RepeatIt>)>,
    close: Query<&Interaction, (Changed<Interaction>, With<CloseRepeat>)>,
    stop: Query<&Interaction, (Changed<Interaction>, With<StopLoop>)>,
    outbox: Option<Res<NetOutbox>>,
    mut loops: ResMut<Loops>,
) {
    let pressed = |i: &Interaction| *i == Interaction::Pressed;
    let Some(outbox) = outbox else { return };
    if stop.iter().any(pressed) {
        outbox.submit_msg(ClientMsg::RepeatLoop { times: 0 });
    }
    if loops.open && (esc.owns(EscSurface::Repeat) || close.iter().any(pressed)) {
        loops.open = false;
    }
    if offers.iter().any(pressed) {
        let most = loops.offer.as_ref().map_or(1, |offer| offer.most);
        loops.times = loops.times.clamp(1, most.max(1));
        loops.open = !loops.open;
    }
    if let Some((_, to)) = times.iter().find(|(i, _)| pressed(i)) {
        loops.times = to.0;
    }
    if go.iter().any(pressed) && loops.open {
        loops.open = false;
        outbox.submit_msg(ClientMsg::RepeatLoop { times: loops.times });
    }
}

pub fn show_button(loops: Res<Loops>, takeback: Res<Takeback>, mut buttons: Query<&mut Node, With<RepeatButton>>) {
    for mut node in &mut buttons {
        ui::show(&mut node, loops.offer.is_some() && !loops.is_going() && takeback.asked.is_none());
    }
}

pub fn sync_panel(mut commands: Commands, loops: Res<Loops>, fonts: Res<UiFonts>, panels: Query<Entity, With<RepeatPanel>>) {
    if !loops.is_changed() {
        return;
    }
    panels.iter().for_each(|e| commands.entity(e).despawn());
    let Some(offer) = loops.offer.as_ref().filter(|_| loops.open) else { return };
    let f = &*fonts;
    let place = Node {
        position_type: PositionType::Absolute,
        // Beside the button, as the take-back list is.
        right: Val::Px(crate::systems::game_ui::COLUMN_WIDTH + 18.0),
        bottom: Val::Px(10.0),
        width: Val::Px(400.0),
        padding: UiRect::all(Val::Px(14.0)),
        border_radius: BorderRadius::all(theme::RADIUS_PANEL),
        ..column(10.0)
    };
    let shown = (BackgroundColor(theme::panel_bg()), RepeatPanel, InGameRoot, GlobalZIndex(theme::layer::MODAL));
    commands.spawn((place, shown)).with_children(|p| {
        p.spawn(ui::heading(f, "Do that again", 17.0));
        p.spawn(column(3.0)).with_children(|c| {
            let plays = offer.plays.len();
            // A round can be a long one.
            for play in offer.plays.iter().take(MOST_PLAYS) {
                c.spawn(body(f, format!("• {}", sentence(play))));
            }
            if plays > MOST_PLAYS {
                c.spawn(note(f, format!("and {} more", plays - MOST_PLAYS)));
            }
        });
        if !offer.each.is_empty() {
            p.spawn(text(f, format!("Each time: {}.", offer.each.join(", ")), 14.0, theme::text_good()));
        }
        let (times, most) = (loops.times, offer.most.max(1));
        let small = |p: &mut ChildSpawnerCommands, label: &str, to: u32| {
            ui::with_node(button(p, f, label, Look::Plain, Times(to.clamp(1, most))), |mut n| n.padding = UiRect::axes(Val::Px(10.0), Val::Px(6.0)));
        };
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), ..ui::row(6.0) }).with_children(|r| {
            small(r, "−10", times.saturating_sub(10));
            small(r, "−1", times.saturating_sub(1));
            r.spawn((text(f, times.to_string(), 20.0, theme::TEXT_PRIMARY), TextLayout::justify(Justify::Center), Node {
                min_width: Val::Px(48.0),
                ..default()
            }));
            small(r, "+1", times + 1);
            small(r, "+10", times + 10);
            small(r, "+100", times + 100);
            small(r, "Most", most);
        });
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..ui::row(8.0) }).with_children(|r| {
            button(r, f, format!("Repeat {}", so_often(times)), Look::Primary, RepeatIt).insert(StartHere);
            button(r, f, "Close (Esc)", Look::Plain, CloseRepeat);
        });
        p.spawn(note(f, "It stops by itself if something gets in the way, or if the game is over. Undo takes all of it back."));
    });
}

/// More things to do in a round than this are counted.
const MOST_PLAYS: usize = 6;

fn sentence(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

pub fn sync_going(
    mut commands: Commands,
    loops: Res<Loops>,
    view: Res<CurrentView>,
    fonts: Res<UiFonts>,
    banners: Query<Entity, With<GoingBanner>>,
    mut texts: Query<&mut Text, With<GoingText>>,
) {
    let (Some((by, done, times)), Some(cv)) = (loops.going, &view.0) else {
        banners.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let ours = by == cv.your_seat;
    let who = if ours { "Repeating it".to_string() } else { format!("{} repeats a loop", seat_label(&cv.players, cv.your_seat, by)) };
    let line = format!("↻ {who}: {done} of {times}");
    if !banners.is_empty() {
        texts.iter_mut().for_each(|mut t| ui::set_text(&mut t, &line));
        return;
    }
    let place = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(86.0),
        left: Val::Px(0.0),
        width: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        ..default()
    };
    let on_top = (TopBanner { rank: Rank::Question, rest: 86.0 }, GlobalZIndex(theme::layer::BANNER_URGENT));
    commands.spawn((place, GoingBanner, on_top, InGameRoot, Pickable::IGNORE)).with_children(|row| {
        let bar = Node {
            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..ui::row(10.0)
        };
        row.spawn((bar, BackgroundColor(theme::hud_bg()))).with_children(|bar| {
            bar.spawn((text(&fonts, line, 15.0, theme::TEXT_INFO), GoingText));
            if ours {
                let bg = theme::BUTTON_NEUTRAL_BG;
                let node = Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                };
                bar.spawn((Button, node, BackgroundColor(bg), HoverTint::new(bg), StopLoop))
                    .with_child(text(&fonts, "Stop", 14.0, theme::TEXT_PRIMARY));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn offer(most: u32) -> LoopView {
        LoopView { plays: vec!["activate Kiki-Jiki on Pestermite".into()], each: vec!["1 more Pestermite".into()], most }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Loops>().init_resource::<UiFonts>().init_resource::<EscFocus>().init_resource::<Takeback>();
        app.init_resource::<CurrentView>().init_resource::<GameLog>();
        app
    }

    fn hear(app: &mut App, news: LoopNews) {
        let world = app.world_mut();
        world.resource_scope(|world, mut loops: Mut<Loops>| {
            world.resource_scope(|world, mut takeback: Mut<Takeback>| {
                world.resource_scope(|world, view: Mut<CurrentView>| {
                    loops.hear(news, &mut takeback, &view, &mut world.resource_mut::<GameLog>(), 0.0);
                });
            });
        });
    }

    fn said(app: &mut App) -> Vec<String> {
        app.world_mut().run_system_once(sync_panel).unwrap();
        app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
    }

    /// It is offered until something else happens, never more often than it can be done,
    /// and what was chosen is what the match is told.
    #[test]
    fn a_number_of_times_is_chosen() {
        let mut app = app();
        let (tx, sent) = std::sync::mpsc::channel();
        app.insert_resource(NetOutbox::new(tx));
        hear(&mut app, LoopNews::Offer(Some(offer(6))));
        let button = app.world_mut().spawn((Interaction::Pressed, RepeatButton)).id();
        app.world_mut().run_system_once(press).unwrap();
        app.world_mut().despawn(button);
        assert!(app.world().resource::<Loops>().open);
        let shown = said(&mut app);
        for line in ["• Activate Kiki-Jiki on Pestermite", "Each time: 1 more Pestermite.", "Repeat 6 times"] {
            assert!(shown.iter().any(|one| one == line), "{line}: {shown:?}");
        }
        for (times, said) in [(3, "Repeat 3 times"), (1, "Repeat once")] {
            let more = app.world_mut().spawn((Interaction::Pressed, Times(times))).id();
            app.world_mut().run_system_once(press).unwrap();
            app.world_mut().despawn(more);
            assert!(self::said(&mut app).iter().any(|one| one == said), "{said}");
        }
        app.world_mut().spawn((Interaction::Pressed, RepeatIt));
        app.world_mut().run_system_once(press).unwrap();
        assert!(matches!(sent.try_recv(), Ok(ClientMsg::RepeatLoop { times: 1 })));
        assert!(!app.world().resource::<Loops>().open && said(&mut app).is_empty());
    }

    /// Another player's loop is asked about like a take-back; then it goes on, and the
    /// log says how it went.
    #[test]
    fn a_loop_of_anothers_is_asked_about() {
        let mut app = app();
        hear(&mut app, LoopNews::Asked { by: 1, times: 50, what: offer(999), seconds: 20, waiting: vec![0] });
        let asked = app.world().resource::<Takeback>().asked.clone().unwrap();
        assert_eq!((asked.by, asked.repeat.as_ref().map(|(times, _)| *times)), (1, Some(50)));
        hear(&mut app, LoopNews::Going { by: 1, done: 3, times: 50 });
        assert!(app.world().resource::<Takeback>().asked.is_none() && app.world().resource::<Loops>().is_going());
        hear(&mut app, LoopNews::Over { by: 1, said: "Bob repeated it 50 times".into() });
        assert!(!app.world().resource::<Loops>().is_going());
        let log: Vec<&str> = app.world().resource::<GameLog>().entries.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(log, ["⟲ P1 asked to repeat a loop 50 times", "↻ Bob repeated it 50 times"]);
    }
}
