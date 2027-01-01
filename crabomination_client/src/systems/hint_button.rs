//! The Hint button (and its key, `Q` by default): ask the match what the bot
//! would do for you (`server::hint`), then show it — a "Suggested: cast
//! Lightning Bolt" banner, and a ping on the card when it is on the table.
//!
//! The suggestion is the local pilot's own pick — the same search the bots
//! play — so it takes as long as a bot's move; the banner says it is
//! thinking meanwhile. It clears when the game moves on or after
//! [`SHOW_SECS`]. Asked again while it stands, the best moves are shown beside
//! each other ([`crate::systems::compare`]).

use bevy::prelude::*;
use crabomination::card::CardId;
use crabomination::net::{ClientMsg, ClientView};

use crate::net_plugin::{CurrentView, NetOutbox, ServerLink};
use crate::theme::{self, UiFonts};
use crate::ui_button::{Button, Interaction};

/// How long a suggestion stays up.
pub const SHOW_SECS: f32 = 10.0;

/// What a position is told from the next by: whatever somebody does changes one of
/// these.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Position {
    turn: (u32, usize, crabomination::game::TurnStep),
    /// The stack, the cards on the table and how many of them are tapped.
    table: [usize; 3],
    hands: Vec<usize>,
    asked: bool,
}

pub(crate) fn position(cv: &ClientView) -> Position {
    Position {
        turn: (cv.turn, cv.priority, cv.step),
        table: [cv.stack.len(), cv.battlefield.len(), cv.battlefield.iter().filter(|p| p.tapped).count()],
        hands: cv.players.iter().map(|p| p.hand.len()).collect(),
        asked: cv.pending_decision.is_some(),
    }
}

/// The hint asked for, or the one shown.
#[derive(Resource, Default)]
pub struct SuggestedMove {
    /// Asked and not yet answered.
    pub waiting: bool,
    /// The banner's text; empty when nothing is shown.
    pub text: String,
    pub card: Option<CardId>,
    /// When the answer came, for the expiry and the ping.
    pub at: f32,
    /// What the game looked like when it was asked: a suggestion for a
    /// position that has moved on is stale.
    asked_in: Option<Position>,
    /// It was pressed again, for the best moves beside each other, which say as much.
    pub seen: bool,
    /// The card last pinged, so a streamed leader that changes card pings
    /// the new one once.
    pinged: Option<CardId>,
}

impl SuggestedMove {
    /// Fold the server's answer in.
    pub fn receive(&mut self, label: Option<String>, card: Option<CardId>, note: String, now: f32) {
        self.waiting = false;
        self.at = now;
        self.card = card;
        self.text = match label {
            Some(label) => format!("Suggested: {label}"),
            None => format!("No hint: {note}"),
        };
    }

    /// A streamed partial answer (`ServerMsg::HintProgress`): the search's
    /// leader so far, shown while it keeps thinking. Ignored once the final
    /// answer is in or when nothing was asked.
    pub fn progress(&mut self, label: &str, card: Option<CardId>, win: f32, runner_up: Option<(String, f32)>, done: u32, budget: u32) {
        if !self.waiting {
            return;
        }
        let pct = |w: f32| (w.clamp(0.0, 1.0) * 100.0).round() as i32;
        let mut text = format!("Thinking ({done}/{budget}): {label} — {}%", pct(win));
        if let Some((r, rw)) = runner_up {
            text.push_str(&format!(" · next best: {r} — {}%", pct(rw)));
        }
        self.text = text;
        self.card = card;
    }

    /// Whether there is a move named, for the position `cv` shows.
    pub fn stands(&self, cv: &ClientView) -> bool {
        !self.waiting && self.text.starts_with("Suggested") && self.asked_in.as_ref() == Some(&position(cv))
    }

    fn clear(&mut self) {
        self.seen = false;
        self.waiting = false;
        self.text.clear();
        self.card = None;
        self.pinged = None;
    }
}

#[derive(Component)]
pub struct HintButton;

#[derive(Component)]
pub struct HintBanner;

#[derive(Component)]
pub struct HintBannerText;

/// The hint key or button: ask, once at a time.
pub fn request_hint(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    button: Query<&Interaction, (Changed<Interaction>, With<HintButton>)>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    mut hint: ResMut<SuggestedMove>,
) {
    let key = !text_input.typing() && binds.just_pressed(&keyboard, crate::keybinds::Action::Hint);
    let clicked = button.iter().any(|i| *i == Interaction::Pressed);
    // The second time it is for the moves beside each other.
    if !(key || clicked) || hint.waiting || std::mem::take(&mut hint.seen) {
        return;
    }
    let (Some(outbox), Some(cv)) = (outbox, view.0.as_ref()) else { return };
    // Watching, there is no move of yours to think about, and no answer comes.
    if crate::systems::watching::is_watching(cv) {
        return;
    }
    outbox.submit_msg(ClientMsg::RequestHint);
    hint.waiting = true;
    hint.text = "Thinking about your move…".to_string();
    hint.card = None;
    hint.asked_in = Some(position(cv));
}

/// Show (or clear) the banner, and ping the suggested card while it shows.
pub fn sync_hint_banner(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    link: Res<ServerLink>,
    binds: Res<crate::keybinds::Keybinds>,
    moves: Res<crate::systems::compare::Moves>,
    mut hint: ResMut<SuggestedMove>,
    mut ping: ResMut<crate::systems::log_links::BoardPing>,
    banner: Query<Entity, With<HintBanner>>,
    mut text: Query<&mut Text, With<HintBannerText>>,
) {
    let now = time.elapsed_secs();
    // Stale once the position has moved on, or after a while.
    let moved_on = view.0.as_ref().zip(hint.asked_in.as_ref()).is_some_and(|(cv, asked)| position(cv) != *asked);
    let told = now - hint.at > SHOW_SECS || moves.is_open();
    if !hint.text.is_empty() && !hint.waiting && (moved_on || told) {
        hint.clear();
    }
    let stands = view.0.as_ref().is_some_and(|cv| hint.stands(cv)) && link.speaks(13);
    let said = if stands { format!("{}   ({} again: your best moves)", hint.text, binds.label(crate::keybinds::Action::Hint)) } else { hint.text.clone() };
    // Ping the suggested card: the answer's, and a streamed leader's each
    // time it changes card.
    if hint.is_changed()
        && let Some(card) = hint.card
        && (!hint.waiting || hint.pinged != Some(card))
    {
        ping.ping(card, now);
        hint.pinged = Some(card);
    }
    match (hint.text.is_empty(), banner.iter().next()) {
        (true, Some(e)) => commands.entity(e).despawn(),
        (true, None) => {}
        (false, Some(_)) => {
            for mut t in &mut text {
                if t.0 != said {
                    t.0.clone_from(&said);
                }
            }
        }
        (false, None) => {
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        // Under the pending-cast banner's slot (64 px), which
                        // a cast the hint prompts can open.
                        top: Val::Px(104.0),
                        left: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    HintBanner,
                    crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Hint, rest: 104.0 },
                    crate::systems::game_ui::InGameRoot,
                    Pickable::IGNORE,
                    GlobalZIndex(theme::layer::BANNER),
                ))
                .with_children(|row| {
                    row.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(Val::Px(12.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(theme::hud_bg()),
                        BorderColor::all(theme::ACCENT_GOLD),
                        Pickable::IGNORE,
                    ))
                    .with_children(|chip| {
                        chip.spawn((
                            Text::new(said.clone()),
                            ui_fonts.tf(14.0),
                            TextColor(theme::ACCENT_GOLD),
                            HintBannerText,
                            Pickable::IGNORE,
                        ));
                    });
                });
        }
    }
}

/// The Hint button in the action column, with ` (key)` behind its name.
pub fn spawn_hint_button(p: &mut ChildSpawnerCommands, node: Node, tf: &impl Fn(f32) -> TextFont, key: &str) {
    p.spawn((
        node,
        BackgroundColor(theme::BUTTON_NEUTRAL_BG),
        theme::HoverTint::new(theme::BUTTON_NEUTRAL_BG),
        Button,
        HintButton,
        crate::systems::hover_tip::HoverTip::new("What the bot would do now if it were you. Press it again for your best moves beside each other, and what the others would do then."),
    ))
    .with_children(|b| {
        b.spawn((Text::new(format!("Hint{key}")), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_reads_as_a_suggestion_or_a_reason() {
        let mut h = SuggestedMove { waiting: true, ..default() };
        h.receive(Some("cast Lightning Bolt".into()), Some(CardId(3)), String::new(), 1.0);
        assert!(!h.waiting);
        assert_eq!(h.text, "Suggested: cast Lightning Bolt");
        assert_eq!(h.card, Some(CardId(3)));
        h.receive(None, None, "it isn't your move".into(), 2.0);
        assert_eq!(h.text, "No hint: it isn't your move");
    }
}
