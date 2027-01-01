//! "Since your last turn": what the others did, over the log as your turn
//! begins.
//!
//! A bot's turn is over in a moment, and a pod's three of them passed with
//! nothing left to read but a log with a line for every step. This keeps what
//! matters to the next decision: the cards they played, who attacked you, and
//! what it cost you. A card's name shows the card.
//!
//! It goes when your turn does. Its key shows it again until your next one, and
//! the Settings row switches off its coming up unasked.

use std::collections::BTreeMap;

use bevy::prelude::*;
use crabomination::card::CardId;
use crabomination::net::{ClientView, GameEventWire};

use crate::config::GameplayConfig;
use crate::game::CardNames;
use crate::keybinds::{Action, Keybinds, key_text};
use crate::net_plugin::{CurrentView, LatestServerEvents};
use crate::systems::game_ui::player_stats::seat_color;
use crate::systems::game_ui::{InGameRoot, player_name};
use crate::systems::ui_card_hover::UiCardHover;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// More cards than this on a line are counted.
const MOST_NAMED: usize = 6;

/// A card a line names.
type Named = (CardId, String);

/// What one other player has done since we last had the turn.
#[derive(Default, Clone, Debug, PartialEq)]
struct Did {
    cast: Vec<CardId>,
    /// Of those, the ones that were countered.
    countered: Vec<CardId>,
    /// Tokens.
    made: Vec<CardId>,
    lands: Vec<CardId>,
    attacked: Vec<CardId>,
    discarded: Vec<CardId>,
}

/// What we had as our own turn went by.
#[derive(Default, Clone, Debug)]
struct Ours {
    life: i32,
    permanents: Vec<Named>,
}

/// One line of the recap.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Whose doing, in their seat's color. None for what we have lost.
    seat: Option<usize>,
    words: String,
    cards: Vec<Named>,
    /// To our good.
    good: bool,
}

#[derive(Resource, Default, Clone)]
pub struct Recap {
    did: BTreeMap<usize, Did>,
    ours: Option<Ours>,
    /// It is a turn of ours.
    our_turn: bool,
    /// The one of our turns it was last told in: a team's begins for each of them.
    told_in: Option<u32>,
    /// What was told as our last turn began.
    lines: Vec<Line>,
    open: bool,
}

impl Recap {
    /// Take in what has happened, and what `cv` shows after it. It opens as our
    /// turn begins with something to tell, if it `may`.
    pub(crate) fn follow(&mut self, events: &[GameEventWire], names: &CardNames, cv: &ClientView, may: bool) {
        let me = cv.your_seat;
        // Partners who share their turns do nothing behind our back.
        let ours = |seat: usize| seat == me || cv.shared_team_turns && cv.same_team(seat, me);
        for event in events {
            match event {
                GameEventWire::TurnStarted { player, turn } if ours(*player) => {
                    if self.told_in.replace(*turn) == Some(*turn) {
                        continue;
                    }
                    self.lines = self.told(names, cv);
                    self.did.clear();
                    self.our_turn = true;
                    self.open = may && !self.lines.is_empty();
                }
                GameEventWire::TurnStarted { .. } => {
                    self.our_turn = false;
                    self.open = false;
                }
                GameEventWire::SpellCast { player, card_id, .. } if !ours(*player) => {
                    self.did.entry(*player).or_default().cast.push(*card_id);
                }
                GameEventWire::SpellCountered { card_id, .. } => {
                    if let Some(did) = self.did.values_mut().find(|did| did.cast.contains(card_id)) {
                        did.countered.push(*card_id);
                    }
                }
                // Down to seven cards at the end of our own turn is no news.
                GameEventWire::CardDiscarded { player, card_id } if !ours(*player) || *player == me && !self.our_turn => {
                    self.did.entry(*player).or_default().discarded.push(*card_id);
                }
                GameEventWire::LandPlayed { player, card_id, played: true } if !ours(*player) => {
                    self.did.entry(*player).or_default().lands.push(*card_id);
                }
                GameEventWire::TokenCreated { card_id } => {
                    if let Some(p) = cv.battlefield.iter().find(|p| p.id == *card_id && !ours(p.controller)) {
                        self.did.entry(p.controller).or_default().made.push(*card_id);
                    }
                }
                GameEventWire::AttackerDeclared(id) => {
                    let Some(p) = cv.battlefield.iter().find(|p| p.id == *id && !ours(p.controller)) else { continue };
                    // A view from after the combat no longer says at whom.
                    if p.defending_player.map_or(cv.players.len() == 2, ours) {
                        self.did.entry(p.controller).or_default().attacked.push(*id);
                    }
                }
                _ => {}
            }
        }
        // By the view as well: a game that goes on may do so in the middle of one.
        self.our_turn = cv.has_turn(me);
        if self.our_turn {
            let mine = cv.battlefield.iter().filter(|p| p.controller == me).map(|p| (p.id, p.name.clone()));
            self.ours = Some(Ours { life: life(cv), permanents: mine.collect() });
        }
    }

    /// What there is to tell. Nothing for a turn or a round in which nobody
    /// did more than play a land.
    ///
    /// The cards are named only now: a card out of a hand we don't see has no
    /// name yet as it is cast.
    fn told(&self, names: &CardNames, cv: &ClientView) -> Vec<Line> {
        let named = |ids: &[CardId]| -> Vec<Named> {
            ids.iter().filter_map(|id| Some((*id, names.by_id.get(id)?.clone()))).collect()
        };
        let mut lines = Vec::new();
        for (&seat, did) in self.did.iter().filter(|(seat, _)| **seat != cv.your_seat) {
            let (tried, cast): (Vec<CardId>, Vec<CardId>) = did.cast.iter().partition(|id| did.countered.contains(id));
            let said = [
                ("cast", named(&cast)),
                ("tried to cast", named(&tried)),
                ("made", named(&did.made)),
                ("attacked you with", named(&did.attacked)),
                ("discarded", named(&did.discarded)),
            ];
            for (words, cards) in said.into_iter().filter(|(_, cards)| !cards.is_empty()) {
                lines.push(Line { seat: Some(seat), words: words.into(), cards, good: false });
            }
        }
        let Some(ours) = &self.ours else { return lines };
        let gone = |(id, _): &&Named| !cv.battlefield.iter().any(|p| p.id == *id && p.controller == cv.your_seat);
        let lost: Vec<Named> = ours.permanents.iter().filter(gone).cloned().collect();
        if !lost.is_empty() {
            lines.push(Line { seat: None, words: "You lost".into(), cards: lost, good: false });
        }
        if let Some(discarded) = self.did.get(&cv.your_seat).map(|did| named(&did.discarded)).filter(|cards| !cards.is_empty()) {
            lines.push(Line { seat: None, words: "You discarded".into(), cards: discarded, good: false });
        }
        if life(cv) != ours.life {
            let words = format!("Your life: {} → {}", ours.life, life(cv));
            lines.push(Line { seat: None, words, cards: Vec::new(), good: life(cv) > ours.life });
        }
        if lines.is_empty() {
            return lines;
        }
        // Said only beside something else.
        for (&seat, did) in self.did.iter().filter(|(_, did)| !did.lands.is_empty()) {
            let at = lines.iter().rposition(|l| l.seat.is_some_and(|s| s <= seat)).map_or(0, |i| i + 1);
            lines.insert(at, Line { seat: Some(seat), words: "played".into(), cards: named(&did.lands), good: false });
        }
        lines
    }
}

impl Recap {
    /// To make room.
    pub(crate) fn close(&mut self) {
        self.open = false;
    }
}

#[cfg(test)]
impl Recap {
    /// What the open panel says, a line each.
    pub(crate) fn said(&self) -> Vec<String> {
        let line = |line: &Line| line.cards.iter().fold(line.words.clone(), |said, (_, name)| format!("{said} {name}"));
        self.lines.iter().filter(|_| self.open).map(line).collect()
    }
}

fn life(cv: &ClientView) -> i32 {
    cv.players.iter().find(|p| p.seat == cv.your_seat).map_or(0, |p| p.life)
}

/// Keep up with the game, off its events and the view they led to.
pub fn follow_the_others(
    events: Res<LatestServerEvents>,
    names: Res<CardNames>,
    view: Res<CurrentView>,
    gameplay: Res<GameplayConfig>,
    mut recap: ResMut<Recap>,
) {
    if events.0.is_empty() && !view.is_changed() {
        return;
    }
    let Some(cv) = view.0.as_ref().filter(|cv| !crate::systems::watching::is_watching(cv)) else { return };
    recap.bypass_change_detection().follow(&events.0, &names, cv, gameplay.turn_recap);
    if events.0.iter().any(|e| matches!(e, GameEventWire::TurnStarted { .. })) {
        recap.set_changed();
    }
}

/// The panel.
#[derive(Component)]
pub struct RecapPanel;

/// A panel that goes over the log (`game_ui::position_log_below_opponents`): this one,
/// or the best moves (`systems::compare`).
#[derive(Component)]
pub struct OverTheLog;

#[derive(Component)]
pub struct CloseRecap;

/// Its key shows it and closes it, and so does its button.
pub fn toggle_recap(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    view: Res<CurrentView>,
    close: Query<&Interaction, (Changed<Interaction>, With<CloseRecap>)>,
    moves: Res<crate::systems::compare::Moves>,
    mut recap: ResMut<Recap>,
) {
    // There is room for one of them.
    if recap.open && moves.is_open() {
        recap.open = false;
        return;
    }
    // A prompt has the letters (a color's are W U B R G).
    let asked = view.0.as_ref().is_none_or(|cv| cv.pending_decision.as_ref().is_some_and(|pd| pd.acting_player == cv.your_seat));
    if !asked && !text_input.typing() && binds.just_pressed(&keyboard, Action::Recap) {
        recap.open = !recap.open;
    } else if close.iter().any(|i| *i == Interaction::Pressed) {
        recap.open = false;
    }
}

/// Put it up as it opens, and take it down as it closes. The guided game tells what happened itself, in the same place.
pub fn sync_recap(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    view: Res<CurrentView>,
    lesson: Res<crate::lesson::Lesson>,
    panel: Query<Entity, With<RecapPanel>>,
    recap: Res<Recap>,
) {
    if !recap.is_changed() && !lesson.is_changed() {
        return;
    }
    panel.iter().for_each(|e| commands.entity(e).despawn());
    let Some(cv) = view.0.as_ref().filter(|_| recap.open && !lesson.is_coaching()) else { return };
    let node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(120.0),
        right: Val::Px(10.0),
        width: Val::Px(280.0),
        padding: UiRect::all(Val::Px(8.0)),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(5.0),
        overflow: Overflow::clip(),
        ..default()
    };
    commands.spawn((node, BackgroundColor(theme::hud_bg()), RecapPanel, OverTheLog, InGameRoot)).with_children(|p| {
        p.spawn((
            Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|head| {
            head.spawn((Text::new("Since your last turn"), fonts.tf(13.0), TextColor(theme::ACCENT_GOLD), Pickable::IGNORE));
            let bg = theme::BUTTON_NEUTRAL_BG;
            head.spawn((
                Node { padding: UiRect::horizontal(Val::Px(7.0)), ..crate::systems::game_ui::action_node(20.0) },
                BackgroundColor(bg),
                HoverTint::new(bg),
                Button,
                CloseRecap,
            ))
            .with_child((key_text(Action::Recap, "Close ({})"), fonts.tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
        });
        if recap.lines.is_empty() {
            p.spawn((Text::new("Nothing to speak of"), fonts.tf(12.0), TextColor(theme::text_muted()), Pickable::IGNORE));
        }
        for line in &recap.lines {
            spawn_line(p, &fonts, cv, line);
        }
    });
}

fn spawn_line(p: &mut ChildSpawnerCommands, fonts: &UiFonts, cv: &ClientView, line: &Line) {
    let row = Node { flex_wrap: FlexWrap::Wrap, align_items: AlignItems::Center, column_gap: Val::Px(4.0), row_gap: Val::Px(3.0), ..default() };
    p.spawn((row, Pickable::IGNORE)).with_children(|row| {
        let mut word = |text: String, color: Color| {
            row.spawn((Text::new(text), fonts.tf(12.0), TextColor(color), Pickable::IGNORE));
        };
        match line.seat {
            Some(seat) => {
                word(player_name(cv, seat), seat_color(seat));
                word(line.words.clone(), theme::text_body());
            }
            None => word(line.words.clone(), if line.good { theme::text_good() } else { theme::text_danger() }),
        }
        for (name, id, n) in grouped(&line.cards).into_iter().take(MOST_NAMED) {
            let bg = theme::BUTTON_NEUTRAL_BG;
            row.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(bg),
                HoverTint::new(bg),
                Button,
                UiCardHover::card(name, Some(id)),
            ))
            .with_child((
                Text::new(if n > 1 { format!("{n} × {name}") } else { name.to_string() }),
                fonts.tf(12.0),
                TextColor(theme::TEXT_PRIMARY),
                Pickable::IGNORE,
            ));
        }
        let more = grouped(&line.cards).len().saturating_sub(MOST_NAMED);
        if more > 0 {
            row.spawn((Text::new(format!("and {more} more")), fonts.tf(12.0), TextColor(theme::text_muted()), Pickable::IGNORE));
        }
    });
}

/// Each name once, in order, with how many there are of it.
fn grouped(cards: &[Named]) -> Vec<(&str, CardId, usize)> {
    let mut out: Vec<(&str, CardId, usize)> = Vec::new();
    for (id, name) in cards {
        match out.iter_mut().find(|(n, ..)| n == name) {
            Some((.., n)) => *n += 1,
            None => out.push((name, *id, 1)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;
    use crabomination::game::GameState;

    /// A round of a pod as its events and views come in: what was played, who
    /// came at us, what we lost; an attack on somebody else is not our news,
    /// and it all goes when our turn does.
    #[test]
    fn a_round_is_told_as_our_turn_begins() {
        let mut state = crabomination::demo::build_commander_state_seeded(7);
        let mut known = CardNames::default();
        let mut on = |state: &mut GameState, seat: usize, card| {
            let card: crabomination::card::CardDefinition = card;
            let name = card.name.to_string();
            let id = state.add_card_to_battlefield(seat, card);
            known.by_id.insert(id, name);
            id
        };
        let mine = on(&mut state, 0, catalog::grizzly_bears());
        let angel = on(&mut state, 1, catalog::serra_angel());
        let dragon = on(&mut state, 2, catalog::shivan_dragon());
        let forest = on(&mut state, 1, catalog::forest());
        let soldier = on(&mut state, 1, catalog::savannah_lions());
        let opt = on(&mut state, 1, catalog::opt());
        let shock = on(&mut state, 0, catalog::shock());
        state.active_player_idx = 0;
        let view = |state: &GameState| crabomination::server::view::project(state, 0);
        let mut recap = Recap::default();
        recap.follow(&[], &known, &view(&state), true);
        assert!(recap.our_turn, "gone on with in the middle of it");

        state.active_player_idx = 1;
        let mut cv = view(&state);
        for p in &mut cv.battlefield {
            p.defending_player = [(angel, 0), (dragon, 3)].iter().find(|(id, _)| *id == p.id).map(|(_, at)| *at);
        }
        let events = [
            GameEventWire::TurnStarted { player: 1, turn: 2 },
            GameEventWire::LandPlayed { player: 1, card_id: forest, played: true },
            GameEventWire::SpellCast { player: 1, card_id: angel, face: Default::default() },
            GameEventWire::SpellCast { player: 1, card_id: opt, face: Default::default() },
            GameEventWire::SpellCountered { card_id: opt, player: 1 },
            GameEventWire::AttackerDeclared(angel),
            GameEventWire::AttackerDeclared(dragon),
            GameEventWire::TokenCreated { card_id: soldier },
            GameEventWire::CardDiscarded { player: 0, card_id: shock },
        ];
        // Out of their hands, so nobody has named them yet.
        recap.follow(&events, &CardNames::default(), &cv, true);
        assert!(!recap.open, "not before our turn");

        state.active_player_idx = 0;
        state.players[0].life -= 4;
        state.battlefield.retain(|c| c.id != mine);
        recap.follow(&[GameEventWire::TurnStarted { player: 0, turn: 5 }], &known, &view(&state), true);
        assert!(recap.open);
        let said: Vec<(Option<usize>, &str, Vec<&str>)> = recap
            .lines
            .iter()
            .map(|l| (l.seat, l.words.as_str(), l.cards.iter().map(|(_, n)| n.as_str()).collect()))
            .collect();
        assert_eq!(
            said,
            [
                (Some(1), "cast", vec!["Serra Angel"]),
                (Some(1), "tried to cast", vec!["Opt"]),
                (Some(1), "made", vec!["Savannah Lions"]),
                (Some(1), "attacked you with", vec!["Serra Angel"]),
                (Some(1), "played", vec!["Forest"]),
                (None, "You lost", vec!["Grizzly Bears"]),
                (None, "You discarded", vec!["Shock"]),
                (None, "Your life: 40 → 36", vec![]),
            ]
        );

        // The turn of a team begins for each of them, and is told of once.
        recap.follow(&[GameEventWire::TurnStarted { player: 0, turn: 5 }], &known, &view(&state), true);
        assert!(recap.open && recap.lines.len() == 8);

        // A round of lands is not worth a word.
        let cleanup = GameEventWire::CardDiscarded { player: 0, card_id: shock };
        recap.follow(&[cleanup, GameEventWire::TurnStarted { player: 1, turn: 6 }], &known, &view(&state), true);
        assert!(!recap.open && !recap.lines.is_empty(), "gone with our turn, and there to ask for");
        let land = GameEventWire::LandPlayed { player: 1, card_id: forest, played: true };
        recap.follow(&[land, GameEventWire::TurnStarted { player: 0, turn: 9 }], &known, &view(&state), true);
        assert!(!recap.open && recap.lines.is_empty(), "{:?}", recap.lines);

        // Switched off, it is told and not shown.
        recap.follow(&events, &known, &cv, false);
        recap.follow(&[GameEventWire::TurnStarted { player: 0, turn: 13 }], &known, &view(&state), false);
        assert!(!recap.open && !recap.lines.is_empty());
    }
}
