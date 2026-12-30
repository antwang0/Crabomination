//! Whoever hosts a game online wants to leave while others play in it. It can go
//! on at the computer of one of them (`crabomination::server::handover`): here is
//! what the host decides on, what the others are asked, and the way there.

use std::time::{Duration, Instant};

use bevy::prelude::*;
use crabomination::net::{ClientMsg, HandOver, HandOverAnswer};
use crabomination::server::handover::{Handing, Progress};

use crate::net_plugin::{CurrentView, MatchEnded, NetOutbox, RESUME_STORAGE_KEY, ResumeInfo, ServerLink, leave_match};
use crate::online::{Hosting, Reaching};
use crate::systems::game_ui::table_awareness::seat_label;
use crate::systems::top_banners::{NARROW, Question, spawn_questions};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, all_of, button, column, heading, row, text};

// ── Whoever hosts ────────────────────────────────────────────────────────────

/// What ends our server.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Then {
    StopHosting,
    Quit,
    /// Into the version that was just downloaded.
    Restart,
}

/// What we are about to do, while others play on our server.
#[derive(Resource, Default)]
pub(crate) struct Goodbye(Option<Leaving>);

struct Leaving {
    then: Then,
    stage: Stage,
}

enum Stage {
    /// The others who play here.
    Ask(Vec<String>),
    /// The same, if all of them are in a tournament: that can't go on elsewhere.
    Event(Vec<String>),
    Handing(Handing),
    /// Why a game stays here.
    Stuck(String),
    /// Everything goes on elsewhere, and the players are being told.
    Done(String, Instant),
}

/// How long the last of what they are told may take on its way.
const PARTING: Duration = Duration::from_millis(1500);

impl Goodbye {
    pub(crate) fn is_open(&self) -> bool {
        self.0.is_some()
    }

    /// Before `then`: ask what becomes of the others' games. `false` if there are
    /// none.
    pub(crate) fn ask(&mut self, hosting: &Hosting, resume: &ResumeInfo, then: Then) -> bool {
        let others = hosting.company(resume.token.as_deref());
        if others.is_empty() {
            return false;
        }
        let all_in_event = hosting.in_event(resume.token.as_deref()).len() == others.len();
        let stage = if all_in_event { Stage::Event(others) } else { Stage::Ask(others) };
        self.0 = Some(Leaving { then, stage });
        true
    }
}

/// For a button that ends our server.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Bye<'w, 's> {
    goodbye: ResMut<'w, Goodbye>,
    resume: Res<'w, ResumeInfo>,
    commands: Commands<'w, 's>,
}

impl Bye<'_, '_> {
    pub(crate) fn say(&mut self, hosting: &Hosting, then: Then) {
        if !self.goodbye.ask(hosting, &self.resume, then) {
            self.commands.queue(move |world: &mut World| go(world, then));
        }
    }
}

impl Leaving {
    /// What the dialog says, and its buttons, the one to press first.
    fn page(&self) -> (String, Vec<(&'static str, Look, Press)>) {
        let anyway = match self.then {
            Then::StopHosting => "Stop Hosting",
            Then::Quit => "Quit Anyway",
            Then::Restart => "Restart Anyway",
        };
        let without = (anyway, Look::Plain, Press::Anyway);
        let stay = |label| (label, Look::Quiet, Press::Stay);
        let hand = |label| (label, Look::Main, Press::HandOver);
        match &self.stage {
            Stage::Ask(others) => {
                let names = named(others);
                let (are, theirs) = if others.len() == 1 { ("is", "theirs") } else { ("are", "one of theirs") };
                let text = format!(
                    "{names} {are} still playing on this computer. The game can go on at {theirs}, and you can come \
                     back to it there. If you stop it, it waits here until you host again."
                );
                (text, vec![hand("Hand It Over"), without, stay("Stay")])
            }
            Stage::Event(others) => {
                let are = if others.len() == 1 { "is" } else { "are" };
                let text = format!(
                    "{} {are} still in a tournament on this computer, which can't go on without it. If you stop it, \
                     everyone's place and the games wait here until you host again.",
                    named(others),
                );
                (text, vec![(anyway, Look::Main, Press::Anyway), stay("Stay")])
            }
            Stage::Handing(handing) => (under_way(handing.progress().as_deref()), vec![stay("Cancel")]),
            Stage::Stuck(why) => {
                let text = format!("The game is still here: {why}. If you stop it, it waits here until you host again.");
                (text, vec![hand("Ask Again"), without, stay("Stay")])
            }
            Stage::Done(where_to, _) => (where_to.clone(), vec![]),
        }
    }
}

fn named(names: &[String]) -> String {
    all_of(&names.iter().map(String::as_str).collect::<Vec<_>>())
}

fn under_way(progress: Option<&[Progress]>) -> String {
    let progress = progress.unwrap_or_default();
    let moving = progress.iter().find_map(|p| match p {
        Progress::Moving(name) => Some(format!("Moving the game to {name}'s computer...")),
        _ => None,
    });
    let asking = progress.iter().find_map(|p| match p {
        Progress::Asking(names) => Some(format!("Asking {} whether it can go on at theirs...", named(names))),
        _ => None,
    });
    moving.or(asking).unwrap_or_else(|| "Asking the others...".into())
}

/// `None` while a game is still on its way; an error is why one stays.
fn outcome(progress: &[Progress]) -> Option<Result<String, String>> {
    let mut moved = Vec::new();
    let mut stuck = None;
    for p in progress {
        match p {
            Progress::Asking(_) | Progress::Moving(_) => return None,
            Progress::Moved(name) => moved.push(format!("{name}'s")),
            Progress::Failed(why) => stuck = Some(why.clone()),
            Progress::Over => {}
        }
    }
    Some(match stuck {
        Some(why) => Err(why),
        None if moved.is_empty() => Ok("Nobody plays here any more.".into()),
        None => Ok(format!("The game goes on at {} computer.", named(&moved))),
    })
}

#[derive(Component)]
pub(crate) struct GoodbyePage;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Press {
    HandOver,
    /// Without them.
    Anyway,
    Stay,
}

pub(crate) fn show_goodbye(
    mut commands: Commands,
    goodbye: Res<Goodbye>,
    fonts: Res<UiFonts>,
    page: Query<Entity, With<GoodbyePage>>,
    mut shown: Local<Option<String>>,
) {
    let now = goodbye.0.as_ref().map(Leaving::page);
    let says = now.as_ref().map(|(text, _)| text.clone());
    if *shown == says && page.is_empty() == says.is_none() {
        return;
    }
    *shown = says;
    page.iter().for_each(|e| commands.entity(e).despawn());
    let Some((says, buttons)) = now else { return };
    let f = &*fonts;
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let layer = GlobalZIndex(theme::layer::GOODBYE);
    commands.spawn((whole, layer, BackgroundColor(theme::OVERLAY_BG_HEAVY), GoodbyePage)).with_children(|root| {
        let node = Node {
            width: Val::Px(560.0),
            max_width: Val::Percent(96.0),
            padding: UiRect::all(Val::Px(24.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..column(16.0)
        };
        root.spawn((node, BackgroundColor(theme::panel_bg()))).with_children(|p| {
            p.spawn(heading(f, "Others Are Playing Here", 22.0));
            p.spawn(text(f, says, 16.0, theme::TEXT_PRIMARY));
            p.spawn(row(10.0)).with_children(|r| {
                for (label, look, press) in buttons {
                    button(r, f, label, look, press);
                }
            });
        });
    });
}

/// The dialog's buttons, Esc, and how it goes with the games.
pub(crate) fn say_goodbye(
    mut goodbye: ResMut<Goodbye>,
    hosting: Res<Hosting>,
    resume: Res<ResumeInfo>,
    names: Query<(&Interaction, &Press), Changed<Interaction>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    config: Option<Res<crate::config::ConfigStore>>,
    mut commands: Commands,
) {
    let Some(leaving) = &goodbye.0 else { return };
    let then = leaving.then;
    let esc = keys.is_some_and(|k| k.just_pressed(KeyCode::Escape)).then_some(Press::Stay);
    let pressed = names.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, press)| *press).or(esc);
    match (pressed, &leaving.stage) {
        (Some(Press::HandOver), Stage::Ask(_) | Stage::Stuck(_)) => {
            let by = config.map(|c| c.0.gameplay.player_name.clone()).unwrap_or_default();
            let stage = match hosting.hand_over(resume.token.clone(), crate::menu::sanitize_name(&by)) {
                Some(handing) => Stage::Handing(handing),
                None => Stage::Done("Nobody plays here any more.".into(), Instant::now()),
            };
            goodbye.0 = Some(Leaving { then, stage });
        }
        (Some(Press::Anyway), Stage::Ask(_) | Stage::Event(_) | Stage::Stuck(_)) => {
            goodbye.0 = None;
            commands.queue(move |world: &mut World| go(world, then));
        }
        (Some(Press::Stay), stage) if !matches!(stage, Stage::Done(..)) => {
            hosting.stay();
            goodbye.0 = None;
        }
        (_, Stage::Handing(handing)) => {
            let stage = match handing.progress().as_deref().and_then(outcome) {
                None => return,
                Some(Ok(where_to)) => Stage::Done(where_to, Instant::now()),
                Some(Err(why)) => Stage::Stuck(why),
            };
            goodbye.0 = Some(Leaving { then, stage });
        }
        (_, Stage::Done(_, since)) if since.elapsed() > PARTING => {
            goodbye.0 = None;
            commands.queue(move |world: &mut World| go(world, then));
        }
        _ => {}
    }
}

/// Do it.
pub(crate) fn go(world: &mut World, then: Then) {
    let mut exit = || world.write_message(AppExit::Success);
    let says = match then {
        Then::StopHosting => {
            world.resource_mut::<Hosting>().stop();
            String::new()
        }
        Then::Quit => {
            exit();
            return;
        }
        Then::Restart => match crate::install::restart() {
            Ok(()) => {
                exit();
                return;
            }
            Err(why) => format!("The new version didn't start: {why}. Close the game and open it again."),
        },
    };
    if let Some(mut status) = world.get_resource_mut::<crate::menu::MenuStatus>() {
        status.0 = says;
    }
}

/// The window's own way to close it, which is as good as "Quit". Pressed again,
/// it closes.
pub(crate) fn close_window(
    mut asked: MessageReader<bevy::window::WindowCloseRequested>,
    mut goodbye: ResMut<Goodbye>,
    hosting: Res<Hosting>,
    resume: Res<ResumeInfo>,
    mut exit: MessageWriter<AppExit>,
) {
    if asked.read().count() > 0 && (goodbye.is_open() || !goodbye.ask(&hosting, &resume, Then::Quit)) {
        exit.write(AppExit::Success);
    }
}

// ── The other players ────────────────────────────────────────────────────────

/// How long the router may take to say whether it lets the others in.
const ROUTER: Duration = Duration::from_secs(12);

/// Where we are with a game whose host leaves.
#[derive(Resource, Default)]
pub(crate) struct MovingOn {
    now: Ours,
    /// We started a server for it, which has no use otherwise.
    started: bool,
    /// The game's record, as far as it is here.
    record: String,
    /// The seat whose server we are looking for.
    reaching: Option<(usize, Reaching)>,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
enum Ours {
    #[default]
    Nothing,
    Asked { by: String, online: bool },
    /// Our server is on, and the router is asked to let the others in.
    Opening(Instant),
    /// They know where it is.
    Offered,
    /// Someone else has a server for it.
    Trying(String),
}

impl MovingOn {
    #[cfg(test)]
    pub(crate) fn is_asked(&self) -> bool {
        matches!(self.now, Ours::Asked { .. })
    }
}

fn answer(world: &World, answer: HandOverAnswer) {
    if let Some(outbox) = world.get_resource::<NetOutbox>() {
        outbox.submit_msg(ClientMsg::HandOver { answer });
    }
}

/// `ServerMsg::HandOver`.
pub(crate) fn step(world: &mut World, step: HandOver) {
    let name = |world: &World, seat: usize| {
        let cv = world.resource::<CurrentView>().0.as_ref();
        cv.map_or_else(String::new, |cv| seat_label(&cv.players, cv.your_seat, seat))
    };
    match step {
        HandOver::Asked { by, online } => {
            if !Hosting::CAN {
                return answer(world, HandOverAnswer::No);
            }
            let mut ours = world.resource_mut::<MovingOn>();
            // Asked again, with a server ready: it still is.
            if ours.now == Ours::Offered || matches!(ours.now, Ours::Opening(_)) {
                ours.now = Ours::Opening(Instant::now());
            } else {
                ours.now = Ours::Asked { by, online };
            }
        }
        HandOver::Try { host, at } => {
            let who = name(world, host);
            let mut ours = world.resource_mut::<MovingOn>();
            ours.reaching = Some((host, Reaching::start(at)));
            // Who has yet to answer may still be needed.
            if !matches!(ours.now, Ours::Asked { .. } | Ours::Opening(_)) {
                ours.now = Ours::Trying(who);
            }
        }
        HandOver::Keep { game, record, last } => {
            let mut ours = world.resource_mut::<MovingOn>();
            ours.record.push_str(&record);
            if last {
                let record = std::mem::take(&mut ours.record);
                let ok = world.resource::<Hosting>().receive(&game, &record);
                answer(world, HandOverAnswer::Kept { ok });
            }
        }
        HandOver::Moved { host, at, code, turn } => {
            let who = name(world, host);
            let ours = world.resource::<CurrentView>().0.as_ref().is_some_and(|cv| cv.your_seat == host);
            let addr = if ours { world.resource::<Hosting>().local_addr() } else { Some(at) };
            *world.resource_mut::<MovingOn>() = MovingOn::default();
            let addr = addr.unwrap_or_default();
            // To find it again if we don't get there now.
            crate::asides::note(world, code, turn, addr.clone());
            crate::storage::remove(RESUME_STORAGE_KEY);
            if world.resource::<Goodbye>().is_open() {
                let why = format!("The game goes on at {who}'s computer. You can go on with it there, under Online.");
                return leave_match(world, why);
            }
            let to = if ours { "your".to_string() } else { format!("{who}'s") };
            world.resource_mut::<ResumeInfo>().move_to(addr, to);
        }
        HandOver::Settled => stop(world),
    }
}

/// Nothing comes of it here.
fn stop(world: &mut World) {
    let was = std::mem::take(&mut *world.resource_mut::<MovingOn>());
    let mut hosting = world.resource_mut::<Hosting>();
    if was.started && hosting.playing() == 0 {
        hosting.stop();
    }
}

/// Bring a yes to its end: a server, addresses for the others, and whether we
/// reach someone else's.
pub(crate) fn go_along(world: &mut World) {
    let ours = world.resource::<MovingOn>();
    if ours.now == Ours::Nothing && ours.reaching.is_none() {
        return;
    }
    if world.resource::<ServerLink>().lost || world.get_resource::<NetOutbox>().is_none() {
        return stop(world);
    }
    if let Some((host, reaching)) = &ours.reaching
        && let Some(nth) = reaching.done()
    {
        answer(world, HandOverAnswer::Reached { host: *host, nth });
        world.resource_mut::<MovingOn>().reaching = None;
    }
    let ours = world.resource::<MovingOn>();
    if let Ours::Opening(since) = ours.now {
        let hosting = world.resource::<Hosting>();
        if hosting.asks_router() && since.elapsed() < ROUTER {
            return;
        }
        answer(world, HandOverAnswer::Host { at: hosting.addresses() });
        world.resource_mut::<MovingOn>().now = Ours::Offered;
    }
}

#[derive(Component)]
pub(crate) struct MovingPanel;

#[derive(Component)]
pub(crate) struct MovingLine;

#[derive(Component)]
pub(crate) struct Mine(pub(crate) bool);

/// What the panel says, and whether there is something to answer.
fn question(now: &Ours) -> Option<(String, bool)> {
    Some(match now {
        Ours::Nothing => return None,
        Ours::Asked { by, .. } => {
            (format!("{by} has to go, and the game runs on their computer. Can it go on on yours?"), true)
        }
        Ours::Opening(_) => ("Getting your computer ready for the game...".into(), false),
        Ours::Offered => ("Your computer is ready. Seeing whether the others reach it...".into(), false),
        Ours::Trying(who) => (format!("The game is about to move to {who}'s computer..."), false),
    })
}

pub(crate) fn sync_moving_panel(
    mut commands: Commands,
    ours: Res<MovingOn>,
    ended: Res<MatchEnded>,
    fonts: Res<UiFonts>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    panel: Query<Entity, With<MovingPanel>>,
    mut shown: Local<(Option<(String, bool)>, bool)>,
) {
    let says = question(&ours.now).filter(|_| ended.0.is_none());
    let width = windows.single().map_or(f32::MAX, |w| w.width() / scale.map_or(1.0, |s| s.0));
    let show = (says, width < NARROW);
    if *shown == show && panel.is_empty() == show.0.is_none() {
        return;
    }
    panel.iter().for_each(|e| commands.entity(e).despawn());
    let questions = show.0.iter().map(|(text, open)| {
        let yes = ("Yes, Host It", theme::BUTTON_PRIMARY_BG, Mine(true));
        let buttons = if *open { vec![yes, ("No", theme::BUTTON_NEUTRAL_BG, Mine(false))] } else { vec![] };
        Question { text: text.clone(), line: MovingLine, buttons }
    });
    spawn_questions(&mut commands, &fonts, MovingPanel, show.1, questions.collect());
    *shown = show;
}

pub(crate) fn answer_moving(
    buttons: Query<(&Interaction, &Mine), Changed<Interaction>>,
    config: Option<Res<crate::config::ConfigStore>>,
    mut commands: Commands,
) {
    let Some((_, &Mine(yes))) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    let player = config.map(|c| c.0.gameplay.player_name.clone()).unwrap_or_default();
    commands.queue(move |world: &mut World| have_it(world, yes, &player));
}

fn have_it(world: &mut World, yes: bool, player: &str) {
    let Ours::Asked { online, .. } = world.resource::<MovingOn>().now else { return };
    let mut started = false;
    let ready = yes && {
        let mut hosting = world.resource_mut::<Hosting>();
        started = !hosting.is_on();
        hosting.open_for_all(&crate::menu::sanitize_name(player), online).inspect_err(|e| eprintln!("host: {e}")).is_ok()
    };
    let mut ours = world.resource_mut::<MovingOn>();
    ours.started |= started && ready;
    ours.now = if ready { Ours::Opening(Instant::now()) } else { Ours::Nothing };
    if !ready {
        answer(world, HandOverAnswer::No);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_hears_how_it_goes() {
        let bob = || "Bob".to_string();
        assert_eq!(under_way(None), "Asking the others...");
        let asking = Progress::Asking(vec![bob(), "Cid".into()]);
        assert_eq!(under_way(Some(std::slice::from_ref(&asking))), "Asking Bob and Cid whether it can go on at theirs...");
        let both = [asking.clone(), Progress::Moving(bob())];
        assert_eq!(under_way(Some(&both)), "Moving the game to Bob's computer...");
        assert_eq!(outcome(&both), None);
        let there = Progress::Moved(bob());
        assert_eq!(outcome(&[there.clone(), Progress::Over]), Some(Ok("The game goes on at Bob's computer.".into())));
        assert_eq!(outcome(&[]), Some(Ok("Nobody plays here any more.".into())));
        assert_eq!(outcome(&[there, Progress::Failed("why".into())]), Some(Err("why".into())));

        let page = |stage| Leaving { then: Then::Quit, stage }.page();
        let (says, buttons) = page(Stage::Ask(vec![bob()]));
        assert!(says.starts_with("Bob is still playing on this computer. The game can go on at theirs,"), "{says}");
        assert_eq!(buttons.iter().map(|b| b.0).collect::<Vec<_>>(), ["Hand It Over", "Quit Anyway", "Stay"]);
        let (says, buttons) = page(Stage::Event(vec![bob(), "Cid".into()]));
        assert!(says.starts_with("Bob and Cid are still in a tournament on this computer,"), "{says}");
        assert_eq!(buttons.iter().map(|b| b.0).collect::<Vec<_>>(), ["Quit Anyway", "Stay"]);
        assert!(page(Stage::Stuck("nobody else is there".into())).0.starts_with("The game is still here: nobody else"));
        assert!(page(Stage::Done("Gone.".into(), Instant::now())).1.is_empty());
    }
}
