//! "Why?": what else a bot could have done, and how it rated each
//! (`crabomination::server::why`).
//!
//! The match numbers the bots' moves ([`BotMoves`]). The log's line about one ends in
//! "Why?", and a click on it opens the panel: the best of what it had to choose from,
//! with the chances it saw after each, and which of them it did. From there Earlier and
//! Later go from move to move, those that left no line among them: a pass is a choice
//! too.

use bevy::prelude::*;
use crabomination::net::{ClientMsg, GameEventWire, WhyView};

use crate::game::CardNames;
use crate::net_plugin::{CurrentView, NetOutbox};
use crate::systems::compare::{self, Moves};
use crate::systems::game_ui::{InGameRoot, player_name};
use crate::systems::recap::{OverTheLog, Recap};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// Which of this frame's events are the bots' moves: where each one's begin, and its
/// number.
#[derive(Resource, Default)]
pub struct BotMoves(Vec<(usize, u64)>);

impl BotMoves {
    /// A new frame. A move whose events haven't come yet is still to be told.
    pub(crate) fn next_frame(&mut self, events: usize) {
        self.0.retain_mut(|(at, _)| std::mem::take(at) == events);
    }

    /// What comes after the first `events` of this frame is move `id`.
    pub(crate) fn hear(&mut self, events: usize, id: u64) {
        self.0.push((events, id));
    }

    /// `events` in parts: those that are something a bot did are alone, with its number.
    pub(crate) fn apart<'a>(&self, events: &'a [GameEventWire]) -> Vec<(&'a [GameEventWire], Option<u64>)> {
        let (mut parts, mut from) = (Vec::new(), 0);
        for (i, (at, id)) in self.0.iter().enumerate() {
            let until = self.0.get(i + 1).map_or(events.len(), |(next, _)| *next).min(events.len());
            let Some(deed) = (*at..until).find(|e| is_deed(&events[*e])) else { continue };
            parts.push((&events[from..deed], None));
            parts.push((&events[deed..=deed], Some(*id)));
            from = deed + 1;
        }
        parts.push((&events[from..], None));
        parts
    }
}

/// Whether that is something a player does, and not what comes of it.
fn is_deed(event: &GameEventWire) -> bool {
    use GameEventWire as E;
    matches!(
        event,
        E::SpellCast { .. }
            | E::LandPlayed { played: true, .. }
            | E::AbilityActivated { .. }
            | E::LoyaltyAbilityActivated { .. }
            | E::AttackerDeclared(_)
            | E::BlockerDeclared { .. }
    )
}

/// A line of the log about this move of a bot's: a click on it asks.
#[derive(Component)]
pub struct AsksWhy(pub u64);

/// What is asked about, and what is known of it.
#[derive(Resource, Default)]
pub struct Why {
    asked: Option<u64>,
    view: Option<WhyView>,
}

impl Why {
    pub(crate) fn hear(&mut self, view: WhyView) {
        if self.asked == Some(view.id) {
            self.view = Some(view);
        }
    }

    fn ask(&mut self, id: u64, outbox: &NetOutbox) {
        // The one before stays until the answer is there.
        self.asked = Some(id);
        outbox.submit_msg(ClientMsg::AskWhy { id });
    }
}

#[derive(Component)]
pub struct WhyPanel;

/// To the move before or after.
#[derive(Component)]
pub struct GoToMove(u64);

#[derive(Component)]
pub struct CloseWhy;

pub fn ask_why(
    lines: Query<(&Interaction, &AsksWhy), Changed<Interaction>>,
    steps: Query<(&Interaction, &GoToMove), Changed<Interaction>>,
    close: Query<&Interaction, (Changed<Interaction>, With<CloseWhy>)>,
    outbox: Option<Res<NetOutbox>>,
    (mut why, mut recap): (ResMut<Why>, ResMut<Recap>),
    moves: Res<Moves>,
) {
    let pressed = |i: &Interaction| *i == Interaction::Pressed;
    // There is room for one of them.
    if why.asked.is_some() && (moves.is_open() || close.iter().any(pressed)) {
        *why = Why::default();
        return;
    }
    let line = lines.iter().find(|(i, _)| pressed(i)).map(|(_, line)| line.0);
    let step = steps.iter().find(|(i, _)| pressed(i)).map(|(_, step)| step.0);
    if let (Some(id), Some(outbox)) = (line.or(step), outbox) {
        recap.close();
        why.ask(id, &outbox);
    }
}

pub fn sync_why(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    names: Res<CardNames>,
    view: Res<CurrentView>,
    why: Res<Why>,
    panel: Query<Entity, With<WhyPanel>>,
) {
    if !why.is_changed() {
        return;
    }
    panel.iter().for_each(|e| commands.entity(e).despawn());
    let (Some(asked), Some(cv)) = (why.asked, &view.0) else { return };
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
    let word = |text: String, size: f32, color: Color| (Text::new(text), fonts.tf(size), TextColor(color), Pickable::IGNORE);
    commands.spawn((node, BackgroundColor(theme::hud_bg()), WhyPanel, OverTheLog, InGameRoot)).with_children(|p| {
        let small = |r: &mut ChildSpawnerCommands, label: &str, marker: Option<GoToMove>| {
            let (bg, color) = match marker {
                Some(_) => (theme::BUTTON_NEUTRAL_BG, theme::TEXT_PRIMARY),
                None => (theme::BUTTON_DISABLED_BG, theme::text_muted()),
            };
            let node = Node { padding: UiRect::horizontal(Val::Px(7.0)), ..crate::systems::game_ui::action_node(20.0) };
            let mut b = r.spawn((node, BackgroundColor(bg)));
            b.with_child(word(label.into(), 12.0, color));
            if let Some(marker) = marker {
                b.insert((HoverTint::new(bg), Button, marker));
            }
        };
        let row = Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..default() };
        let known = why.view.as_ref();
        p.spawn((row, Pickable::IGNORE)).with_children(|r| {
            let turn = known.filter(|v| v.turn > 0).map_or(String::new(), |v| format!("Turn {}", v.turn));
            r.spawn((word(turn, 12.0, theme::text_muted()), Node { flex_grow: 1.0, ..default() }));
            small(r, "Earlier", known.and_then(|v| v.earlier).map(GoToMove));
            small(r, "Later", known.and_then(|v| v.later).map(GoToMove));
            let bg = theme::BUTTON_NEUTRAL_BG;
            let node = Node { padding: UiRect::horizontal(Val::Px(7.0)), ..crate::systems::game_ui::action_node(20.0) };
            r.spawn((node, BackgroundColor(bg), HoverTint::new(bg), Button, CloseWhy)).with_child(word("Close".into(), 12.0, theme::TEXT_PRIMARY));
        });
        let Some(v) = known else {
            p.spawn(word("Working it out...".into(), 12.0, theme::text_muted()));
            return;
        };
        if !v.did.is_empty() {
            p.spawn(word(format!("Why did {} {}?", player_name(cv, v.seat), v.did), 14.0, theme::ACCENT_GOLD));
        }
        for (i, one) in v.options.iter().enumerate() {
            compare::spawn_move(p, &fonts, &names, i, one, v.done, "what it did");
        }
        let foot = if v.id == asked && v.done { v.note.as_str() } else { "Working it out..." };
        p.spawn(word(foot.into(), 11.0, theme::text_muted()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardId;

    /// A bot's move is the line about what it did, not one about what came of it, and a
    /// move that did nothing has none.
    #[test]
    fn a_move_goes_with_its_line() {
        let cast = |id: u32| GameEventWire::SpellCast { player: 1, card_id: CardId(id), face: Default::default() };
        let dies = GameEventWire::CreatureDied { card_id: CardId(9) };
        let mut moves = BotMoves::default();
        let events = [dies.clone(), cast(1), dies.clone(), dies.clone(), cast(2)];
        moves.hear(1, 50);
        moves.hear(3, 51);
        moves.hear(4, 52);
        // Its events are still to come.
        moves.hear(5, 53);
        let parts: Vec<(usize, Option<u64>)> = moves.apart(&events).into_iter().map(|(part, id)| (part.len(), id)).collect();
        assert_eq!(parts, [(1, None), (1, Some(50)), (2, None), (1, Some(52)), (0, None)]);
        moves.next_frame(events.len());
        let parts: Vec<_> = moves.apart(&events[1..2]).into_iter().map(|(part, id)| (part.len(), id)).collect();
        assert_eq!(parts, [(0, None), (1, Some(53)), (0, None)]);
        moves.next_frame(1);
        assert_eq!(moves.apart(&events).len(), 1);
    }

    /// Only the answer to what was asked last is shown.
    #[test]
    fn an_answer_is_to_the_last_question() {
        let view = |id| WhyView { id, seat: 1, turn: 2, did: "pass".into(), options: vec![], note: String::new(), done: true, earlier: None, later: None };
        let (tx, sent) = std::sync::mpsc::channel();
        let out = NetOutbox::new(tx);
        let mut why = Why::default();
        why.hear(view(3));
        assert!(why.view.is_none(), "nobody asked");
        why.ask(4, &out);
        why.ask(5, &out);
        why.hear(view(4));
        assert!(why.view.is_none());
        why.hear(view(5));
        assert_eq!(why.view.as_ref().map(|v| v.id), Some(5));
        assert_eq!(sent.try_iter().count(), 2);
    }
}
