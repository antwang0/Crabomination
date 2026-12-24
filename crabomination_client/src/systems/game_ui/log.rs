//! The game log: one coloured, glyph-marked line per server event, the newest
//! on top, in a panel under the opponents.

use super::*;

/// Per-variant log color. Damage / death is red, life-gain green,
/// mana / casts gold, step changes muted, combat orange, etc. Anything
/// not specifically classified falls back to body text.
pub(super) fn event_color(ev: &crabomination::net::GameEventWire) -> Color {
    use crabomination::net::GameEventWire as E;
    match ev {
        E::DamageDealt { .. }
        | E::LifeLost { .. }
        | E::PoisonAdded { .. }
        | E::CreatureDied { .. }
        | E::PlaneswalkerDied { .. } => theme::text_danger(),

        // A seat going out of a pod is the table's biggest event short of
        // the game ending.
        E::PlayerLost { .. } | E::PlayerConceded { .. } => theme::ACCENT_ORANGE,

        // Prevented damage is a protective/beneficial outcome — colour it
        // like life-gain rather than the red damage events.
        E::LifeGained { .. } | E::DamagePrevented { .. } => theme::text_good(),

        E::StepChanged(_) | E::TurnStarted { .. } => theme::text_secondary(),

        // Phasing — a permanent slips out of (or back into) existence. Read
        // as a transient/secondary board event; the glyph carries the cue
        // since the permanent itself vanishes from the board view.
        E::PermanentPhasedOut { .. } => theme::text_secondary(),

        E::CardDrawn { .. }
        | E::CardDiscarded { .. }
        | E::CardMilled { .. }
        | E::ScryPerformed { .. }
        | E::SurveilPerformed { .. }
        | E::TopCardRevealed { .. }
        | E::CardLeftGraveyard { .. } => theme::ACCENT_BLUE,

        E::ManaAdded { .. }
        | E::ColorlessManaAdded { .. }
        | E::SpellCast { .. }
        | E::AbilityActivated { .. }
        | E::LoyaltyAbilityActivated { .. }
        | E::SpellsCopied { .. } => theme::ACCENT_GOLD,

        E::CounterAdded { .. }
        | E::CounterRemoved { .. }
        | E::LoyaltyChanged { .. }
        | E::PumpApplied { .. } => theme::ACCENT_BLUE,

        E::AttackerDeclared(_)
        | E::BlockerDeclared { .. }
        | E::AttackerWentUnblocked { .. }
        | E::CombatResolved
        | E::FirstStrikeDamageResolved => theme::ACCENT_ORANGE,

        E::GameOver { .. } => theme::ACCENT_GOLD,

        // Randomization + resource gains read as gold "value" events.
        E::CoinFlipWon { .. }
        | E::CoinFlipLost { .. }
        | E::DiceRolled { .. }
        | E::Voted { .. }
        | E::VotingFinished
        | E::InitiativeTaken { .. }
        | E::EnergyGained { .. } => theme::ACCENT_GOLD,

        _ => theme::text_body(),
    }
}

/// Leading glyph for a log entry, so the red/green colour coding in
/// [`event_color`] isn't the *only* signal distinguishing harm from
/// benefit (colour-blind accessibility). `▼` = damage / life loss,
/// `✖` = a permanent died, `▲` = life gained / damage prevented. Empty
/// for everything else — the colour + text already carry those.
pub(super) fn event_glyph(ev: &crabomination::net::GameEventWire) -> &'static str {
    use crabomination::net::GameEventWire as E;
    match ev {
        E::DamageDealt { .. } | E::LifeLost { .. } | E::PoisonAdded { .. } => "▼ ",
        E::CreatureDied { .. } | E::PlaneswalkerDied { .. } => "✖ ",
        E::PlayerLost { .. } | E::PlayerConceded { .. } => "☠ ",
        E::LifeGained { .. } | E::DamagePrevented { .. } => "▲ ",
        // Coin flips and die rolls — a die glyph flags randomization outcomes.
        E::CoinFlipWon { .. } | E::CoinFlipLost { .. } | E::DiceRolled { .. } => "⚄ ",
        E::EnergyGained { .. } => "⚡ ",
        // CR 701.38 — each vote on a ballot gets a ticked-box glyph; the
        // tally that closes it gets a filled one.
        E::Voted { .. } => "☑ ",
        E::VotingFinished => "▣ ",
        // CR 727 — the initiative changing hands.
        E::InitiativeTaken { .. } => "🗝 ",
        // Phasing — a hollow circle reads as "now you don't".
        E::PermanentPhasedOut { .. } => "◌ ",
        _ => "",
    }
}

/// The event's primary card, when one is identifiable — drives the log
/// row's hover-preview. Deliberately the high-traffic variants only.
pub(super) fn event_primary_card(ev: &crabomination::net::GameEventWire) -> Option<crabomination::card::CardId> {
    use crabomination::net::GameEventWire as E;
    match ev {
        E::CardDrawn { card_id, .. }
        | E::CardDiscarded { card_id, .. }
        | E::LandPlayed { card_id, .. }
        | E::SpellCast { card_id, .. }
        | E::CardMilled { card_id, .. }
        | E::CreatureDied { card_id }
        | E::CreatureSacrificed { card_id, .. }
        | E::PermanentSacrificed { card_id, .. } => Some(*card_id),
        E::BecameTarget { target, .. } => Some(*target),
        // Ability activations are high-traffic — preview the source permanent
        // (e.g. the adapt/pump creature or the activated planeswalker).
        E::AbilityActivated { source, .. } => Some(*source),
        E::LoyaltyAbilityActivated { planeswalker, .. } => Some(*planeswalker),
        _ => None,
    }
}

/// A line the log gets for something that happened.
#[derive(Clone, Debug)]
pub enum LogLine {
    /// The rule a turn begins with.
    Turn(String),
    Event { text: String, color: Color, card: Option<crate::systems::ui_card_hover::UiCardHover> },
}

/// What `events` say in the log, in order. `view` is what they led to.
pub fn log_lines(
    events: &[crabomination::net::GameEventWire],
    names: &crate::game::CardNames,
    view: Option<&crabomination::net::ClientView>,
) -> Vec<LogLine> {
    use crabomination::net::GameEventWire as E;
    let mut lines = Vec::new();
    for ev in events {
        if let E::TurnStarted { player, turn } = ev {
            let who = view.map(|cv| player_name(cv, *player)).unwrap_or_else(|| format!("P{player}"));
            lines.push(LogLine::Turn(format!("──  Turn {turn} · {who}  ──")));
            // CR 103.5 — name the die-roll winner once, at the top of the
            // log, where the player is already looking. A game line, like the
            // divider above it: a take-back of the mulligan takes both out.
            if *turn == 1
                && let Some(cv) = view
            {
                let starter = player_name(cv, cv.starting_player);
                let text = if cv.starting_player == cv.your_seat {
                    "You are on the play.".to_string()
                } else if cv.your_seat == crabomination::net::SPECTATOR_SEAT {
                    format!("{starter} is on the play.")
                } else {
                    format!("{starter} is on the play — you are on the draw.")
                };
                lines.push(LogLine::Event { text, color: theme::text_body(), card: None });
            }
            continue;
        }
        // Internal/no-display events format to an empty body — skip them
        // rather than emitting a blank log row.
        let body = format_event(ev, names, view);
        if body.is_empty() {
            continue;
        }
        let card = event_primary_card(ev)
            // No name: a card in a hidden zone, with nothing to preview.
            .and_then(|id| Some((id, names.by_id.get(&id)?)))
            .map(|(id, n)| crate::systems::ui_card_hover::UiCardHover::card(n, Some(id)));
        lines.push(LogLine::Event { text: format!("{}{}", event_glyph(ev), body), color: event_color(ev), card });
    }
    lines
}

/// Pretty-print a `GameEventWire` for the in-game log, resolving any
/// CardId via the running `CardNames` map (so the player sees real card
/// names instead of `CardId(N)` debug strings) and seats via the view's
/// player names (instead of `P0`/`P1`). Thin wrapper around the
/// engine-side `GameEventWire::fmt_for_log` so new event variants only
/// need a body added in one place (`crabomination/src/net.rs`).
pub(super) fn format_event(
    ev: &crabomination::net::GameEventWire,
    names: &crate::game::CardNames,
    view: Option<&crabomination::net::ClientView>,
) -> String {
    ev.fmt_for_log(
        &|id| names.get(id),
        &|seat| {
            view.map(|cv| player_name(cv, seat)).unwrap_or_else(|| format!("P{seat}"))
        },
    )
}

pub fn update_log_text(
    mut commands: Commands,
    log: Res<GameLog>,
    ui_fonts: Res<UiFonts>,
    panel_q: Query<Entity, With<GameLogPanel>>,
    mut rows: Query<(Entity, &LogRow, &mut Text, &mut TextColor)>,
    mut empty_hint: Query<&mut Node, With<LogEmptyHint>>,
) {
    if !log.is_changed() {
        return;
    }
    let Ok(panel) = panel_q.single() else { return };
    let hint = if log.entries.is_empty() { Display::Flex } else { Display::None };
    for mut node in &mut empty_hint {
        if node.display != hint {
            node.display = hint;
        }
    }
    // Rows are keyed by the entry's push order and only touched where the log
    // moved: a new entry adds a row at the top, an evicted or cleared one
    // loses its row, and a coalesced repeat rewrites its own text. The log
    // used to be torn down and rebuilt — 200 text rows shaped again — on
    // every change, which during a bot's turn is several times a second.
    let entries: std::collections::HashMap<u64, &crate::game::LogEntry> =
        log.entries.iter().map(|e| (e.seq(), e)).collect();
    let mut shown = HashSet::new();
    for (row_entity, row, mut text, mut color) in &mut rows {
        match entries.get(&row.0) {
            Some(entry) => {
                shown.insert(row.0);
                if text.0 != entry.text {
                    text.0 = entry.text.clone();
                }
                color.set_if_neq(TextColor(entry.color));
            }
            None => commands.entity(row_entity).despawn(),
        }
    }
    // New entries are always newer than every shown row, so they go on top,
    // newest first.
    let mut fresh = Vec::new();
    for entry in log.entries.iter().rev().filter(|e| !shown.contains(&e.seq())) {
        // Turn dividers get a little breathing room above/below so
        // each turn reads as its own block in the scrollback.
        let node = if entry.divider {
            Node { margin: UiRect::vertical(Val::Px(3.0)), ..default() }
        } else {
            Node::default()
        };
        // Rows naming a resolvable card preview it on hover
        // (`ui_card_hover`); the rest stay click-through.
        let mut row = commands.spawn((
            Text::new(entry.text.clone()),
            ui_fonts.tf(12.0),
            TextColor(entry.color),
            node,
            LogRow(entry.seq()),
        ));
        match &entry.card {
            Some(card) => {
                row.insert((Button, card.clone()));
            }
            None => {
                row.insert(Pickable::IGNORE);
            }
        }
        fresh.push(row.id());
    }
    if !fresh.is_empty() {
        commands.entity(panel).insert_children(0, &fresh);
    }
}

/// A game-log row, carrying its entry's [`crate::game::LogEntry::seq`].
#[derive(Component)]
pub struct LogRow(pub u64);

/// Keep the game log positioned just below the opponent status panel. The
/// panel grows with the opponent count (one chip-row each, wrapping to a
/// couple of lines in Commander), so a fixed log `top` would overlap it for
/// 3+ players. Reads the panel's live computed height and parks the log 8px
/// under it. `ComputedNode::size` is in physical px: read as logical, the
/// log sat 45 % of the panel's height too low on a 1.45x display.
pub fn position_log_below_opponents(
    panel_q: Query<&bevy::ui::ComputedNode, With<OpponentStatusPanel>>,
    mut log_q: Query<
        &mut Node,
        Or<(With<GameLogOuterPanel>, With<GameLogStub>, With<crate::lesson::panel::LessonPanel>)>,
    >,
) {
    let Ok(panel) = panel_q.single() else { return };
    let panel_h = panel.size().y * panel.inverse_scale_factor();
    if panel_h <= 0.0 {
        return;
    }
    // Panel sits at top:10; place the log (or its stub) 8px below its
    // bottom edge.
    let target = Val::Px(10.0 + panel_h + 8.0);
    for mut log in &mut log_q {
        if log.top != target {
            log.top = target;
        }
    }
}

/// Fold the game log away (or back) on its key or a click on its stub. A
/// pod's log hangs 420 px down the right side of the table; folded, it is
/// one line. The guided game has its tips there instead.
pub fn toggle_game_log(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    stub: Query<&crate::ui_button::Interaction, (Changed<crate::ui_button::Interaction>, With<GameLogStub>)>,
    lesson: Res<crate::lesson::Lesson>,
    mut collapsed: ResMut<GameLogCollapsed>,
    mut log_q: Query<&mut Node, (With<GameLogOuterPanel>, Without<GameLogStub>)>,
    mut stub_q: Query<&mut Node, (With<GameLogStub>, Without<GameLogOuterPanel>)>,
) {
    let key = !text_input.typing() && binds.just_pressed(&keyboard, crate::keybinds::Action::ToggleLog);
    let clicked = stub.iter().any(|i| *i == crate::ui_button::Interaction::Pressed);
    if key || clicked {
        collapsed.0 = !collapsed.0;
    }
    if !collapsed.is_changed() && !lesson.is_changed() {
        return;
    }
    let (log, stub) = match collapsed.0 {
        // The coach has its place.
        _ if lesson.is_coaching() => (Display::None, Display::None),
        true => (Display::None, Display::Flex),
        false => (Display::Flex, Display::None),
    };
    for mut n in &mut log_q {
        n.display = log;
    }
    for mut n in &mut stub_q {
        n.display = stub;
    }
}

#[cfg(test)]
mod tests {
    use crabomination::card::{CardId, CounterType};
    use crabomination::catalog;
    use crabomination::game::{GameAction, TurnStep};
    use crabomination::net::GameEventWire as E;

    /// Log lines name steps and counters in words, not `Debug` names
    /// ("Step → PreCombatMain", "+1 PlusOnePlusOne on …").
    #[test]
    fn log_lines_name_steps_and_counters_in_words() {
        let name = |_: CardId| "Bear".to_string();
        let pn = |s: usize| format!("P{s}");
        let say = |e: E| e.fmt_for_log(&name, &pn);
        assert_eq!(say(E::StepChanged(TurnStep::PreCombatMain)), "Step → Main 1");
        assert_eq!(
            say(E::CounterAdded { card_id: CardId(1), counter_type: CounterType::PlusOnePlusOne, count: 1 }),
            "Bear got a +1/+1 counter"
        );
        assert_eq!(
            say(E::CounterRemoved { card_id: CardId(1), counter_type: CounterType::Charge, count: 2 }),
            "Bear lost 2 charge counters"
        );
        assert_eq!(CounterType::MinusZeroMinusOne.label(), "-0/-1");
    }

    /// A rejection names the card ("Card CardId(42) is …" reached the log),
    /// but only one the player may see: an opponent's hand card stays
    /// "that card".
    #[test]
    fn rejections_name_the_cards_the_player_can_see() {
        let mut g = crabomination::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
        let theirs = g.add_card_to_hand(1, catalog::lightning_bolt());
        let say = |g: &mut crabomination::game::GameState, action| {
            let e = g.perform_action(action).expect_err("rejected");
            crabomination::server::player_facing_error(g, 0, &e)
        };
        let not_land = say(&mut g, GameAction::PlayLand(bear));
        assert!(not_land.contains("Grizzly Bears") && !not_land.contains("CardId"), "{not_land}");
        let hidden = say(&mut g, GameAction::PlayLand(theirs));
        assert!(!hidden.contains("Lightning Bolt") && !hidden.contains("CardId"), "{hidden}");
    }
}
