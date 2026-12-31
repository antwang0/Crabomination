//! Pointing at a card or a player, so that the whole table sees which one is
//! meant (`.`, or the middle mouse button).
//!
//! The server passes it on if everyone can see the card
//! (`crabomination::net::ClientMsg::Point`). Here a ring in the pointing
//! player's colour lies round it for a few seconds, with their name over it, and
//! the game log says it in words. Someone we have muted points at nothing.

use bevy::camera::visibility::ViewVisibility;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crabomination::card::CardId;
use crabomination::net::{ClientMsg, ClientView, HandCardView, Mark, PlayerView};

use crate::card::{
    BattlefieldCard, CARD_WIDTH, CardHovered, GameCardId, HandCard, PlayerTargetZone, Table,
    layout::{Spread, deck_position, graveyard_position},
};
use crate::game::{GameLog, LogTopic};
use crate::keybinds::{Action, Keybinds};
use crate::net_plugin::{CurrentView, NetOutbox, ServerLink};
use crate::systems::arrows::{ArrowKey, Arrows, Cue, End};
use crate::systems::game_ui::table_awareness::{seat_color, seat_label};
use crate::systems::game_ui::{InGameRoot, PlayerHudPanel};
use crate::systems::gizmos::BoardSpots;
use crate::systems::input_guard::TextInputGuard;
use crate::systems::reactions::Muted;
use crate::systems::ui_card_hover::{UiCardHover, UiCardSources};
use crate::systems::watching::is_watching;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;

/// How long everyone sees it.
const SHOW_SECS: f32 = 4.0;

/// What the server has passed on and is yet to be shown.
#[derive(Resource, Default)]
pub struct Pointed(pub Vec<(usize, Mark)>);

/// Where the players are pointing: each at one thing at a time.
#[derive(Resource, Default)]
pub struct Pointers(Vec<Pointer>);

#[derive(Clone, Copy, PartialEq, Debug)]
struct Pointer {
    by: usize,
    at: Mark,
    since: f32,
}

impl Pointers {
    fn show(&mut self, by: usize, at: Mark, now: f32) {
        self.0.retain(|p| p.by != by);
        self.0.push(Pointer { by, at, since: now });
    }
}

// ── Ours ─────────────────────────────────────────────────────────────────────

/// What is under the pointer: a card on the table or in a list, or a player.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UnderPointer<'w, 's> {
    rows: UiCardSources<'w, 's>,
    cards: Query<'w, 's, (&'static GameCardId, Has<HandCard>), With<CardHovered>>,
    panels: Query<'w, 's, (&'static Interaction, &'static PlayerHudPanel)>,
    zones: Query<'w, 's, &'static PlayerTargetZone, With<CardHovered>>,
}

impl UnderPointer<'_, '_> {
    /// `Err` for a card that only we can see.
    fn mark(&self) -> Option<Result<Mark, ()>> {
        if let Some((card, _)) = self.rows.hovered() {
            return card.id.map(|id| Ok(Mark::Card(id)));
        }
        if let Some((_, panel)) = self.panels.iter().find(|(i, _)| **i != Interaction::None) {
            return Some(Ok(Mark::Player(panel.seat)));
        }
        if let Some((card, in_hand)) = self.cards.iter().next() {
            return Some(if in_hand { Err(()) } else { Ok(Mark::Card(card.0)) });
        }
        self.zones.iter().next().map(|zone| Ok(Mark::Player(zone.0)))
    }
}

/// Bevy system: the key, or the middle mouse button.
#[allow(clippy::too_many_arguments)]
pub fn point(
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    binds: Res<Keybinds>,
    text_input: TextInputGuard,
    under: UnderPointer,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
    mut log: ResMut<GameLog>,
) {
    let key = !text_input.typing() && binds.just_pressed(&keyboard, Action::Point);
    if !key && !mouse.just_pressed(MouseButton::Middle) {
        return;
    }
    let (Some(cv), Some(outbox)) = (&view.0, outbox) else { return };
    if is_watching(cv) || cv.game_over.is_some() || link.lost {
        return;
    }
    if !link.speaks(12) {
        log.push("This server's version of the game can't show the others what you point at");
        return;
    }
    match under.mark() {
        Some(Ok(at)) => outbox.submit_msg(ClientMsg::Point { at }),
        Some(Err(())) => log.push("Only you can see that card: point at one that everyone can"),
        None if key => log.push("Put the pointer on a card or a player first"),
        None => {}
    }
}

// ── Everyone's ───────────────────────────────────────────────────────────────

/// Whether `id` lies in this player's graveyard or command zone.
fn holds(p: &PlayerView, id: CardId) -> bool {
    p.graveyard.iter().any(|c| c.id == id)
        || p.command.iter().any(|c| matches!(c, HandCardView::Known(k) if k.id == id))
}

/// "Bob points at Ann's Llanowar Elves", as `cv`'s viewer reads it.
fn line(cv: &ClientView, by: usize, at: Mark) -> String {
    let who = seat_label(&cv.players, cv.your_seat, by);
    let point = if by == cv.your_seat { "point" } else { "points" };
    let whose = |owner: usize| match owner {
        o if o == cv.your_seat && by == o => "your own ".to_string(),
        o if o == cv.your_seat => "your ".into(),
        o if o == by => "their own ".into(),
        o => format!("{}'s ", seat_label(&cv.players, cv.your_seat, o)),
    };
    let what = match at {
        Mark::Player(seat) if seat == by => (if by == cv.your_seat { "yourself" } else { "themselves" }).into(),
        Mark::Player(seat) if seat == cv.your_seat => "you".into(),
        Mark::Player(seat) => seat_label(&cv.players, cv.your_seat, seat),
        Mark::Card(id) => {
            let owner = match cv.battlefield.iter().find(|c| c.id == id) {
                Some(c) => Some(c.controller),
                None => cv.players.iter().find(|p| holds(p, id)).map(|p| p.seat),
            };
            let name = cv.name_of(id).unwrap_or_else(|| "a card".into());
            format!("{}{name}", owner.map(whose).unwrap_or_default())
        }
    };
    format!("{who} {point} at {what}")
}

/// Put what was pointed at in the log, and up on the table.
pub fn hear_pointing(
    mut heard: ResMut<Pointed>,
    mut pointers: ResMut<Pointers>,
    mut log: ResMut<GameLog>,
    view: Res<CurrentView>,
    muted: Res<Muted>,
    time: Res<Time>,
) {
    if heard.0.is_empty() {
        return;
    }
    let heard = std::mem::take(&mut heard.0);
    let Some(cv) = &view.0 else { return };
    for (by, at) in heard {
        if cv.players.get(by).is_none_or(|p| muted.is(by, &p.name)) {
            continue;
        }
        pointers.show(by, at, time.elapsed_secs());
        let card = match at {
            Mark::Card(id) => cv.name_of(id).map(|name| UiCardHover::card(&name, Some(id))),
            Mark::Player(_) => None,
        };
        log.push_event_with_card(line(cv, by, at), seat_color(by), card, LogTopic::Chat);
    }
}

/// How strong the ring is `t` seconds in, and how much wider than the card.
fn ring_shape(t: f32, still: bool) -> Option<(f32, f32)> {
    if !(0.0..SHOW_SECS).contains(&t) {
        return None;
    }
    let swell = if still { 0.0 } else { (t * std::f32::consts::TAU * 0.8).sin().abs() * (1.0 - t / SHOW_SECS) };
    let fade = ((SHOW_SECS - t) / 0.6).min(1.0);
    Some((1.0 + 0.18 * swell, 0.95 * fade))
}

/// The pointing player's name, over the ring.
#[derive(Component)]
pub struct PointerName(usize);

/// The cards that aren't on the battlefield, where they are.
type Elsewhere<'w, 's> =
    Query<'w, 's, (&'static GlobalTransform, &'static GameCardId, &'static ViewVisibility), (Without<BattlefieldCard>, Without<HandCard>)>;

/// Where `id` is seen: the card, or the pile it lies in.
fn card_spot(cv: &ClientView, board: &BoardSpots, elsewhere: &Elsewhere, id: CardId) -> Option<(Vec3, Vec3, f32)> {
    if let Some(spot) = board.spots().face(id, 0.25) {
        return Some(spot);
    }
    if let Some((at, ..)) = elsewhere.iter().find(|(_, g, seen)| g.0 == id && seen.get()) {
        let normal = at.rotation() * Vec3::Z;
        return Some((at.translation() + normal * 0.25, normal, at.scale().x));
    }
    let owner = cv.players.iter().find(|p| p.graveyard.iter().any(|c| c.id == id))?;
    let table = Table::of(cv);
    let pile = graveyard_position(owner.seat, table, &Spread::of(&cv.battlefield, table));
    Some((pile + Vec3::Y * (crate::card::pile_height(owner.graveyard.len()) + 0.25), Vec3::Y, 1.0))
}

/// Bevy system: the rings, and the names over them, while they last.
#[allow(clippy::too_many_arguments)]
pub fn show_pointing(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<CurrentView>,
    board: BoardSpots,
    elsewhere: Elsewhere,
    motion: Res<crate::systems::animate::ReducedMotion>,
    camera: Query<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    ui_scale: Res<UiScale>,
    fonts: Res<UiFonts>,
    mut pointers: ResMut<Pointers>,
    mut arrows: ResMut<Arrows>,
    mut names: Query<(Entity, &PointerName, &mut Text, &mut Node)>,
) {
    if pointers.0.is_empty() && names.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    pointers.0.retain(|p| ring_shape(now - p.since, true).is_some());
    let mut up = Vec::new();
    if let Some(cv) = &view.0 {
        for p in &pointers.0 {
            let Some((swell, alpha)) = ring_shape(now - p.since, motion.0) else { continue };
            let (at, normal, scale, end) = match p.at {
                Mark::Card(id) => match card_spot(cv, &board, &elsewhere, id) {
                    Some((at, normal, scale)) => (at, normal, scale, End::Card(id)),
                    None => continue,
                },
                Mark::Player(seat) => (deck_position(seat, Table::of(cv)) + Vec3::Y * 0.3, Vec3::Y, 1.2, End::Seat(seat)),
            };
            let radius = CARD_WIDTH * 0.85 * swell * scale;
            let color = seat_color(p.by);
            arrows.ring(ArrowKey::new(Cue::Point, End::Seat(p.by), end), at, radius, normal, color.with_alpha(alpha));
            // Over the far edge of the ring.
            let place = camera.single().ok().and_then(|(cam, eye)| {
                let edge = at + eye.up().normalize_or(Vec3::Y).reject_from(normal).normalize_or(Vec3::NEG_Z) * radius;
                theme::project_to_ui(cam, eye, &ui_scale, edge)
            });
            up.push((p.by, seat_label(&cv.players, cv.your_seat, p.by), place));
        }
    }
    for (e, name, mut text, mut node) in &mut names {
        match up.iter().position(|(by, ..)| *by == name.0).map(|i| up.swap_remove(i)) {
            Some((_, label, place)) => {
                crate::ui_kit::set_text(&mut text, label);
                theme::place_overlay(&mut node, place);
            }
            None => commands.entity(e).despawn(),
        }
    }
    for (by, label, place) in up {
        let Some(at) = place else { continue };
        commands.spawn((
            PointerName(by),
            InGameRoot,
            Text::new(label),
            fonts.tf(14.0),
            TextColor(seat_color(by)),
            TextLayout::no_wrap(),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(at.x),
                top: Val::Px(at.y),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(theme::panel_bg()),
            UiTransform::from_translation(Val2::percent(-50.0, -100.0)),
            GlobalZIndex(theme::layer::CARD_OVERLAY + 1),
            Pickable::IGNORE,
        ));
    }
}

pub fn stop_pointing(mut pointers: ResMut<Pointers>, mut heard: ResMut<Pointed>) {
    pointers.0.clear();
    heard.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardInstance;
    use crabomination::game::GameState;
    use crabomination::player::Player;

    /// Everyone reads it from their own chair.
    #[test]
    fn the_log_says_who_points_at_what() {
        let players = ["Ann", "Bob", "Cid"].into_iter().enumerate().map(|(i, name)| Player::new(i, name));
        let mut state = GameState::new(players.collect());
        let elf = CardId(7);
        state.battlefield.push(CardInstance::new(elf, crabomination::catalog::llanowar_elves(), 0));
        let seen = |by, at| [0, 1, 2].map(|you| line(&crabomination::server::project(&state, you), by, at));
        assert_eq!(
            seen(1, Mark::Card(elf)),
            ["Bob points at your Llanowar Elves", "You point at Ann's Llanowar Elves", "Bob points at Ann's Llanowar Elves"]
        );
        assert_eq!(seen(0, Mark::Card(elf))[..2], ["You point at your own Llanowar Elves", "Ann points at their own Llanowar Elves"]);
        assert_eq!(seen(1, Mark::Player(2)), ["Bob points at Cid", "You point at Cid", "Bob points at you"]);
        assert_eq!(seen(1, Mark::Player(1))[..2], ["Bob points at themselves", "You point at yourself"]);
        assert_eq!(seen(1, Mark::Card(CardId(999)))[0], "Bob points at a card", "it has left the table meanwhile");
    }

    /// One thing each, and not for long.
    #[test]
    fn each_player_points_at_one_thing() {
        let mut pointers = Pointers::default();
        pointers.show(1, Mark::Player(0), 1.0);
        pointers.show(2, Mark::Player(0), 1.0);
        pointers.show(1, Mark::Card(CardId(3)), 2.0);
        let at: Vec<_> = pointers.0.iter().map(|p| (p.by, p.at)).collect();
        assert_eq!(at, [(2, Mark::Player(0)), (1, Mark::Card(CardId(3)))]);
        assert!(ring_shape(0.0, false).is_some() && ring_shape(SHOW_SECS, false).is_none());
        assert!(ring_shape(SHOW_SECS - 0.1, true).unwrap().1 < ring_shape(1.0, true).unwrap().1, "it fades");
    }
}
