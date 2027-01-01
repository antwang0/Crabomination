//! Games online that were put aside, to go on with another day
//! (`crabomination::server::aside`): the table's question whether to, the list
//! of them in the menu, and the way back. Tables where no game was being played
//! are among them (`systems::lobby_ui::aside`).
//!
//! The server keeps the game. We keep where it is, and the token of our seat.

use bevy::prelude::*;
use crabomination::net::{AsideAsked, ClientMsg, ClientView};
use serde::{Deserialize, Serialize};

use crate::menu::MatchFormat;
use crate::net_plugin::{CurrentView, MatchEnded, NetOutbox, RESUME_STORAGE_KEY, ResumeInfo, ServerLink, leave_match};
use crate::systems::game_ui::table_awareness::seat_label;
use crate::systems::top_banners::{NARROW, Question, spawn_questions};
use crate::systems::watching::is_watching;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self, Look, all_of, button, column, row, show, text};

/// Where they are kept (`crate::storage`).
const KEY: &str = "put_aside";
/// As many as are kept.
const MOST: usize = 30;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub(crate) code: String,
    /// The server it is on.
    pub(crate) addr: String,
    /// What our seat is ours by.
    pub(crate) token: String,
    /// `MatchFormat::key`.
    pub(crate) format: String,
    /// The other players, but for bots.
    pub(crate) with: Vec<String>,
    /// 0 for a table where no game was being played.
    turn: u32,
    /// How far that had come.
    #[serde(default)]
    stage: String,
    /// When it was put aside, in seconds since 1970.
    pub(crate) at: u64,
}

impl Kept {
    /// "Commander with Bob and Cleo".
    pub(crate) fn name(&self) -> String {
        let format = MatchFormat::from_cli(&self.format).unwrap_or_default().label();
        let with: Vec<&str> = self.with.iter().map(String::as_str).collect();
        match with.as_slice() {
            [] => format!("{format} against bots"),
            with => format!("{format} with {}", all_of(with)),
        }
    }

    pub(crate) fn about(&self, now: u64) -> String {
        let place = if crate::online::is_here(&self.addr) { ", hosted by you" } else { "" };
        let aside = format!("put aside {}{place}", crate::players::days_ago(self.at, now));
        match (self.turn, self.stage.as_str()) {
            (0, "") => aside.replacen('p', "P", 1),
            (0, stage) => format!("{stage}, {aside}"),
            (turn, _) => format!("Turn {turn}, {aside}"),
        }
    }
}

/// A table where no game is being played: as in [`Kept`].
pub(crate) struct Table {
    pub(crate) format: String,
    pub(crate) with: Vec<String>,
    pub(crate) stage: String,
}

/// The games that were put aside, the latest first.
#[derive(Resource, Default)]
pub(crate) struct Asides(Vec<Kept>);

impl Asides {
    #[cfg(test)]
    pub(crate) fn put(&mut self, game: Kept) {
        self.0.push(game);
    }

    #[cfg(test)]
    pub(crate) fn all(&self) -> &[Kept] {
        &self.0
    }

    pub(crate) fn find(&self, code: &str) -> Option<&Kept> {
        let code = crabomination::invite::normalize_lobby_code(code)?;
        self.0.iter().find(|game| game.code == code)
    }

    /// What to send for a way into the game with this code: ours, if we have a
    /// seat in it.
    pub(crate) fn join(&self, code: String) -> ClientMsg {
        match self.find(&code) {
            Some(game) => ClientMsg::TakeUp { token: game.token.clone() },
            None => ClientMsg::JoinByCode { code },
        }
    }

    fn keep(&mut self, game: Kept) {
        self.0.retain(|g| g.token != game.token);
        self.0.insert(0, game);
        self.0.truncate(MOST);
        self.save();
    }

    /// A table is put aside, and with our seat's `token` we get back to it.
    pub(crate) fn keep_table(&mut self, code: String, addr: String, token: String, table: Table) {
        let Table { format, with, stage } = table;
        let at = crate::systems::match_history::now_secs();
        self.keep(Kept { code, addr, token, format, with, turn: 0, stage, at });
    }

    /// What we had noted of the table with our seat's `token`.
    pub(crate) fn table(&self, token: &str) -> Option<Table> {
        let g = self.0.iter().find(|g| g.token == token)?;
        Some(Table { format: g.format.clone(), with: g.with.clone(), stage: g.stage.clone() })
    }

    /// The seat with this token is no longer one to come back to.
    pub(crate) fn forget_seat(&mut self, token: Option<&String>) {
        if let Some(token) = token {
            self.forget(token);
        }
    }

    fn forget(&mut self, token: &str) {
        let had = self.0.len();
        self.0.retain(|g| g.token != token);
        if self.0.len() != had {
            self.save();
        }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string(&self.0) {
            crate::storage::save(KEY, &json);
        }
    }
}

pub(crate) fn load(mut asides: ResMut<Asides>) {
    if let Some(kept) = crate::storage::load_json(KEY) {
        asides.0 = kept;
    }
}

/// `ServerMsg::PutAside`: note where the game is, and go back to the menu.
pub(crate) fn put_aside(world: &mut World, code: String, turn: u32) {
    if turn == 0 {
        return crate::systems::lobby_ui::table_put_aside(world, code);
    }
    let addr = world.resource::<ResumeInfo>().server_addr.clone();
    if !addr.is_some_and(|addr| note(world, code, turn, addr)) {
        // We only watched.
        return leave_match(world, "The game was put aside. Its players go on with it another day.".into());
    }
    crate::storage::remove(RESUME_STORAGE_KEY);
    leave_match(world, "The game is put aside. Go on with it under Online, whenever everyone has time.".into());
}

/// The game we play waits for us at `addr`. `false` if we have no seat in it.
pub(crate) fn note(world: &mut World, code: String, turn: u32, addr: String) -> bool {
    let Some(token) = world.resource::<ResumeInfo>().token.clone() else { return false };
    let with = players_of(world).unwrap_or_else(|| {
        // We come back from a lost connection, or never got a word of it.
        world.resource::<Asides>().table(&token).map(|t| t.with).unwrap_or_default()
    });
    let format = format_of(world);
    let at = crate::systems::match_history::now_secs();
    world.resource_mut::<Asides>().keep(Kept { code, addr, token, format, with, turn, stage: String::new(), at });
    true
}

/// The other players of the game we see, but for bots.
pub(crate) fn players_of(world: &World) -> Option<Vec<String>> {
    let cv = world.resource::<CurrentView>().0.as_ref()?;
    let link = world.resource::<ServerLink>();
    // The server names its bots, and says a while into the game who isn't one.
    let person = |p: &&crabomination::net::PlayerView| {
        p.seat != cv.your_seat && (link.has_player(p.seat) || crabomination::characters::by_label(&p.name).is_none())
    };
    Some(cv.players.iter().filter(person).map(|p| p.name.clone()).collect())
}

/// The format of the last game online, as [`Kept`] has it.
pub(crate) fn format_of(world: &World) -> String {
    world.get_resource::<crate::systems::game_over::ActiveMatchFormat>().map(|f| f.0.key()).unwrap_or_default()
}

/// The game with our seat's token is over, so there is nothing to go on with.
pub(crate) fn forget_finished(ended: Res<MatchEnded>, resume: Res<ResumeInfo>, mut asides: ResMut<Asides>, mut had: Local<Option<String>>) {
    if let Some(token) = &resume.token {
        if had.as_ref() != Some(token) {
            *had = Some(token.clone());
        }
    } else if ended.0.is_some()
        && let Some(token) = had.take()
        && asides.0.iter().any(|g| g.token == token)
    {
        asides.forget(&token);
    }
}

// ── At the table ─────────────────────────────────────────────────────────────

/// Whether the game can be put aside, and by us.
fn can_put_aside(link: &ServerLink, cv: &ClientView) -> bool {
    let out = cv.players.iter().any(|p| p.seat == cv.your_seat && p.eliminated);
    link.code.is_some() && !link.lost && cv.game_over.is_none() && !is_watching(cv) && !out
}

/// The Esc menu's "Put Aside".
#[derive(Component)]
pub struct PutAsideButton;

pub fn show_put_aside_button(
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    mut buttons: Query<&mut Node, With<PutAsideButton>>,
) {
    let can = view.0.as_ref().is_some_and(|cv| can_put_aside(&link, cv)) && link.aside.is_none();
    for mut node in &mut buttons {
        show(&mut node, can);
    }
}

pub fn press_put_aside_button(
    buttons: Query<&Interaction, (Changed<Interaction>, With<PutAsideButton>)>,
    outbox: Option<Res<NetOutbox>>,
    mut settings: ResMut<crate::systems::quality::SettingsOpen>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed)
        && let Some(outbox) = outbox
    {
        outbox.submit_msg(ClientMsg::PutAside { yes: true });
        settings.0 = false;
    }
}

#[derive(Component)]
pub struct AsidePanel;

#[derive(Component)]
pub struct AsideLine;

#[derive(Component)]
pub struct Answer(bool);

/// What the panel says, and whether we have yet to answer.
fn question(asked: &AsideAsked, cv: &ClientView) -> Option<(String, bool)> {
    let playing = cv.players.iter().any(|p| p.seat == cv.your_seat && !p.eliminated);
    let name = |seat: usize| seat_label(&cv.players, cv.your_seat, seat);
    if playing && asked.waiting.contains(&cv.your_seat) {
        let text = format!("{} would like to put the game aside, and go on with it another day.", name(asked.by));
        return Some((text, true));
    }
    let waiting: Vec<String> = asked.waiting.iter().map(|&seat| name(seat)).collect();
    let waiting = all_of(&waiting.iter().map(String::as_str).collect::<Vec<_>>());
    playing.then(|| (format!("Put the game aside? Waiting for {waiting}."), false))
}

/// Keep the panel up while the table decides whether to put the game aside.
pub fn sync_aside_panel(
    mut commands: Commands,
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    ended: Res<MatchEnded>,
    fonts: Res<UiFonts>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    panel: Query<Entity, With<AsidePanel>>,
    mut shown: Local<(Option<(String, bool)>, bool)>,
) {
    let over = link.lost || ended.0.is_some();
    let asked = link.aside.as_ref().filter(|_| !over).zip(view.0.as_ref()).and_then(|(asked, cv)| question(asked, cv));
    let width = windows.single().map_or(f32::MAX, |w| w.width() / scale.map_or(1.0, |s| s.0));
    let show = (asked, width < NARROW);
    if *shown == show && panel.is_empty() == show.0.is_none() {
        return;
    }
    panel.iter().for_each(|e| commands.entity(e).despawn());
    let questions = show.0.iter().map(|(text, open)| {
        let play_on = ("Play On", theme::BUTTON_NEUTRAL_BG, Answer(false));
        let buttons = match open {
            true => vec![("Put It Aside", theme::BUTTON_PRIMARY_BG, Answer(true)), play_on],
            false => vec![play_on],
        };
        Question { text: text.clone(), line: AsideLine, buttons }
    });
    spawn_questions(&mut commands, &fonts, AsidePanel, show.1, questions.collect());
    *shown = show;
}

pub fn answer_aside(buttons: Query<(&Interaction, &Answer), Changed<Interaction>>, outbox: Option<Res<NetOutbox>>) {
    let Some(outbox) = outbox else { return };
    for (_, Answer(yes)) in buttons.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        outbox.submit_msg(ClientMsg::PutAside { yes: *yes });
    }
}

// ── In the menu ──────────────────────────────────────────────────────────────

/// Where the menu lists them.
#[derive(Component, Default)]
pub(crate) struct AsidesPanel {
    /// Not just the latest.
    all: bool,
}

#[derive(Component)]
pub(crate) struct ContinueButton(pub(crate) String);

#[derive(Component)]
pub(crate) struct ForgetButton(String);

#[derive(Component)]
pub(crate) struct MoreButton;

/// As many as there is room for in the menu, until the others are asked for.
const SHOWN: usize = 2;

pub(crate) fn list_asides(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    asides: Res<Asides>,
    panel: Query<(Entity, Ref<AsidesPanel>)>,
) {
    let Ok((panel, marker)) = panel.single() else { return };
    if !asides.is_changed() && !marker.is_changed() {
        return;
    }
    let f = &*fonts;
    let now = crate::systems::match_history::now_secs();
    let shown = if marker.all { asides.0.len() } else { SHOWN };
    commands.entity(panel).despawn_related::<Children>().with_children(|p| {
        if asides.0.is_empty() {
            return;
        }
        p.spawn(ui_kit::note(f, "Put aside for another day"));
        for game in asides.0.iter().take(shown) {
            p.spawn(row(8.0)).with_children(|r| {
                let words = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(0.0) };
                r.spawn(words).with_children(|c| {
                    c.spawn(text(f, game.name(), 15.0, theme::TEXT_PRIMARY));
                    c.spawn(ui_kit::note(f, game.about(now)));
                });
                button(r, f, "Continue", Look::Primary, ContinueButton(game.token.clone()));
                button(r, f, "Forget", Look::Quiet, ForgetButton(game.token.clone()));
            });
        }
        if asides.0.len() > shown {
            p.spawn(row(0.0)).with_children(|r| {
                button(r, f, format!("Show {} More", asides.0.len() - shown), Look::Plain, MoreButton);
            });
        }
    });
}

pub(crate) fn show_more(
    buttons: Query<&Interaction, (Changed<Interaction>, With<MoreButton>)>,
    mut panel: Query<&mut AsidesPanel>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        panel.iter_mut().for_each(|mut panel| panel.all = true);
    }
}

/// The way back to the game that a "Continue" was just pressed for.
pub(crate) fn continued<'a>(
    asides: &'a Asides,
    buttons: &Query<(&Interaction, &ContinueButton), Changed<Interaction>>,
) -> Option<&'a Kept> {
    let (_, ContinueButton(token)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed)?;
    asides.0.iter().find(|g| g.token == *token)
}

/// "Forget", which asks once more: there is no way back after that.
pub(crate) fn forget_aside(
    buttons: Query<(&Interaction, &ForgetButton), Changed<Interaction>>,
    mut asides: ResMut<Asides>,
    mut status: ResMut<crate::menu::MenuStatus>,
    mut warned: Local<Option<String>>,
) {
    let Some((_, ForgetButton(token))) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    if warned.as_ref() == Some(token) {
        asides.forget(token);
        status.0.clear();
        *warned = None;
    } else {
        status.0 = "You can't get back into the game after that. Press Forget again to forget it.".into();
        *warned = Some(token.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(code: &str, addr: &str, with: &[&str]) -> Kept {
        Kept {
            code: code.into(),
            addr: addr.into(),
            token: format!("t-{code}"),
            format: MatchFormat::COMMANDER.key(),
            with: with.iter().map(|s| s.to_string()).collect(),
            turn: 7,
            stage: String::new(),
            at: 100 * 86_400,
        }
    }

    #[test]
    fn a_code_we_have_a_seat_by_takes_it() {
        let mut asides = Asides::default();
        asides.keep(game("K7QF2", "192.0.2.7:7777", &["Bob", "Cleo"]));
        asides.keep(game("ABCDE", "127.0.0.1:7777", &[]));
        assert!(matches!(asides.join("k7qf2".into()), ClientMsg::TakeUp { token } if token == "t-K7QF2"));
        assert!(matches!(asides.join("ZZZZZ".into()), ClientMsg::JoinByCode { code } if code == "ZZZZZ"));
        let words = |code: &str| {
            let game = asides.find(code).unwrap();
            (game.name(), game.about(103 * 86_400))
        };
        assert_eq!(words("K7QF2"), ("Commander with Bob and Cleo".into(), "Turn 7, put aside 3 days ago".into()));
        assert_eq!(words("ABCDE"), ("Commander against bots".into(), "Turn 7, put aside 3 days ago, hosted by you".into()));

        let table = Kept { turn: 0, ..game("K7QF2", "192.0.2.7:7777", &["Bob"]) };
        assert_eq!(table.about(103 * 86_400), "Put aside 3 days ago");
        let table = Kept { stage: "Drafting, pack 2, pick 5".into(), ..table };
        assert_eq!(table.about(100 * 86_400), "Drafting, pack 2, pick 5, put aside today");

        // The same one again, further on.
        asides.keep(Kept { turn: 9, ..game("K7QF2", "198.51.100.4:7777", &["Bob"]) });
        assert_eq!((asides.0.len(), asides.0[0].turn), (2, 9));
        let kept: Vec<Kept> = crate::storage::load_json(KEY).unwrap();
        assert_eq!(kept, asides.0);
        asides.forget("t-K7QF2");
        assert!(asides.find("K7QF2").is_none());
    }

    #[test]
    fn the_menu_lists_the_latest_and_the_rest_when_asked() {
        let mut asides = Asides::default();
        for code in ["AAAAA", "BBBBB", "CCCCC"] {
            asides.put(game(code, "192.0.2.7:7777", &["Bob"]));
        }
        let mut app = App::new();
        app.init_resource::<UiFonts>().insert_resource(asides).add_systems(Update, (show_more, list_asides).chain());
        app.world_mut().spawn(AsidesPanel::default());
        let listed = |app: &mut App| {
            app.update();
            let mut buttons = app.world_mut().query::<&ContinueButton>();
            buttons.iter(app.world()).count()
        };
        assert_eq!(listed(&mut app), SHOWN);
        let more = app.world_mut().query_filtered::<Entity, With<MoreButton>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(more).insert(Interaction::Pressed);
        assert_eq!(listed(&mut app), 3);
        assert!(app.world_mut().query::<&MoreButton>().iter(app.world()).next().is_none());
    }

    /// The one who asked hears who is still thinking; the others have to say
    /// something; someone who is out, or watches, is left alone.
    #[test]
    fn the_table_is_asked() {
        let players = ["Ann", "Bob", "Cid"].into_iter().enumerate().map(|(i, name)| crabomination::player::Player::new(i, name));
        let state = crabomination::game::GameState::new(players.collect());
        let asked = AsideAsked { by: 0, waiting: vec![1, 2] };
        let at = |seat: usize| crabomination::server::project(&state, seat);
        assert_eq!(question(&asked, &at(0)), Some(("Put the game aside? Waiting for Bob and Cid.".into(), false)));
        let (text, open) = question(&asked, &at(1)).unwrap();
        assert_eq!((text.as_str(), open), ("Ann would like to put the game aside, and go on with it another day.", true));
        let mut out = at(2);
        out.players[2].eliminated = true;
        assert_eq!(question(&asked, &out), None);
        out.your_seat = crabomination::net::SPECTATOR_SEAT;
        assert_eq!(question(&asked, &out), None);
    }
}
