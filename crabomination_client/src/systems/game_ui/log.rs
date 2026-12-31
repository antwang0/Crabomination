//! The game log: one coloured, glyph-marked line per server event, the newest
//! on top, in a panel under the opponents.

use bevy::ecs::system::EntityCommands;
use bevy::ui::ScrollPosition;

use super::*;
use crate::game::{LogEntry, LogTopic};
use crate::systems::scroll::KeepPlace;
use crate::ui_button::Interaction;
use crate::ui_kit::{FieldFocus, Pick, TextField, set_text, show, text_field, with_node};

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
        | E::BecameBlocked { .. }
        | E::CombatResolved
        | E::FirstStrikeDamageResolved => theme::ACCENT_ORANGE,

        E::GameOver { .. } => theme::ACCENT_GOLD,

        // Randomization + resource gains read as gold "value" events.
        E::CoinFlipWon { .. }
        | E::CoinFlipLost { .. }
        | E::DiceRolled { .. }
        | E::PlanarDieRolled { .. }
        | E::Planeswalked { .. }
        | E::SchemeSetInMotion { .. }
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
        E::CoinFlipWon { .. } | E::CoinFlipLost { .. } | E::DiceRolled { .. } | E::PlanarDieRolled { .. } => "⚄ ",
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

/// What the log can be cut down to, to find an event again.
fn event_topic(ev: &crabomination::net::GameEventWire) -> LogTopic {
    use crabomination::net::GameEventWire as E;
    match ev {
        E::LandPlayed { .. }
        | E::SpellCast { .. }
        | E::SpellsCopied { .. }
        | E::SpellCountered { .. }
        | E::SpellTargetChanged { .. }
        | E::AbilityActivated { .. }
        | E::LoyaltyAbilityActivated { .. }
        | E::BecameTarget { .. }
        | E::PlayerBecameTarget { .. }
        | E::CardCycled { .. }
        | E::VehicleCrewed { .. }
        | E::MountSaddled { .. }
        | E::TurnedFaceUp { .. }
        | E::RoomFullyUnlocked { .. }
        | E::ClassLevelReached { .. } => LogTopic::Plays,

        E::AttackerDeclared(_)
        | E::BlockerDeclared { .. }
        | E::AttackerWentUnblocked { .. }
        | E::BecameBlocked { .. }
        | E::CombatResolved
        | E::FirstStrikeDamageResolved
        | E::CreatureFought { .. }
        | E::DamageDealt { .. }
        | E::DamagePrevented { .. }
        | E::LifeLost { .. }
        | E::LifeGained { .. }
        | E::PoisonAdded { .. }
        | E::Regenerated { .. }
        | E::CreatureDied { .. }
        | E::PermanentDied { .. }
        | E::PlaneswalkerDied { .. }
        | E::PlayerLost { .. }
        | E::PlayerConceded { .. }
        | E::GameOver { .. } => LogTopic::Damage,

        _ => LogTopic::Other,
    }
}

/// The card a log row previews on hover: the first its line names.
pub(super) fn event_primary_card(ev: &crabomination::net::GameEventWire) -> Option<crabomination::card::CardId> {
    let first = std::cell::Cell::new(None);
    ev.fmt_for_log(
        &|id| {
            first.set(first.get().or(Some(id)));
            String::new()
        },
        &|_| String::new(),
    );
    first.get()
}

/// A line the log gets for something that happened.
#[derive(Clone, Debug)]
pub enum LogLine {
    /// The rule a turn begins with.
    Turn(String),
    Event {
        text: String,
        color: Color,
        card: Option<crate::systems::ui_card_hover::UiCardHover>,
        about: LogTopic,
    },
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
                } else if super::table_awareness::on_the_play(cv, cv.your_seat) {
                    "Your team is on the play.".to_string()
                } else if cv.your_seat == crabomination::net::SPECTATOR_SEAT {
                    format!("{starter} is on the play.")
                } else {
                    format!("{starter} is on the play — you are on the draw.")
                };
                let mut say = |text| {
                    lines.push(LogLine::Event { text, color: theme::text_body(), card: None, about: LogTopic::Other });
                };
                say(text);
                for player in &cv.players {
                    match player.role {
                        Some(role) if player.seat == cv.your_seat => say(role.told()),
                        Some(role) => say(format!("{} is the {}.", player_name(cv, player.seat), role.label())),
                        None => {}
                    }
                }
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
        let mut text = format!("{}{}", event_glyph(ev), body);
        // Then the others get to know who they were.
        if let E::PlayerLost { player, .. } | E::PlayerConceded { player, .. } = ev
            && let Some(cv) = view
            && let Some(role) = cv.players.iter().find(|p| p.seat == *player).and_then(|p| p.role)
        {
            text += &format!(" ({})", role.label());
        }
        lines.push(LogLine::Event { text, color: event_color(ev), card, about: event_topic(ev) });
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
    in_second_person(&ev.fmt_for_log(
        &|id| names.get(id),
        &|seat| match view.map(|cv| player_name(cv, seat)) {
            // A player who hasn't given a name is called "You".
            Some(name) if name == "You" => YOU.to_string(),
            Some(name) => name,
            None => format!("P{seat}"),
        },
    ))
}

/// Stands for a player called "You" until the sentence around it is read.
const YOU: &str = "\u{1}";

/// The line with the player at [`YOU`] spoken to: "Your Bear", "you lose".
fn in_second_person(line: &str) -> String {
    let starts = line.starts_with(YOU);
    let mut line = line
        .replace("\u{1} is ", "\u{1} are ")
        .replace("\u{1} wins", "\u{1} win")
        .replace("\u{1} takes ", "\u{1} take ");
    if starts {
        line = line.replacen(" their ", " your ", 1);
    }
    if line.contains("\u{1}'s hand or by them") {
        line = line.replace("by them", "by you");
    }
    let mut out = String::with_capacity(line.len() + 8);
    for (i, part) in line.split(YOU).enumerate() {
        let part = if i == 0 {
            part
        } else {
            let first = out.is_empty() || out.ends_with("— ");
            out.push_str(if first { "You" } else { "you" });
            match part.strip_prefix("'s") {
                Some(rest) => {
                    out.push('r');
                    rest
                }
                None => part,
            }
        };
        out.push_str(part);
    }
    out
}

/// How many lines the panel draws at first, and how many more each time it is
/// asked for older ones: a line of text costs layout, and few read further.
const LINES: usize = 200;

/// Which lines of the log are shown.
#[derive(Resource, Default, Clone, PartialEq, Debug)]
pub struct LogView {
    /// Those about this; all of them if none.
    about: Option<LogTopic>,
    /// Whether the search is open, and what it looks for, in lower case.
    finding: bool,
    words: String,
    /// How many older lines than the usual are drawn.
    more: usize,
}

impl LogView {
    fn shows(&self, line: &LogEntry) -> bool {
        self.about.is_none_or(|a| a == line.about) && (self.words.is_empty() || line.text.to_lowercase().contains(&self.words))
    }

    fn everything(&self) -> bool {
        self.about.is_none() && self.words.is_empty()
    }

    /// The lines to show, newest first, and whether there are more than
    /// `most`. A turn's divider shows with what is left of its turn.
    fn lines<'a>(&self, log: &'a GameLog, most: usize) -> (Vec<&'a LogEntry>, bool) {
        let mut lines: Vec<&LogEntry> = Vec::new();
        for line in log.entries.iter().rev() {
            let shown = match line.divider {
                true => self.everything() || lines.last().is_some_and(|l| !l.divider),
                false => self.shows(line),
            };
            if shown {
                if lines.len() == most {
                    return (lines, true);
                }
                lines.push(line);
            }
        }
        (lines, false)
    }
}

/// What pressing something on the log's bar does.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum LogButton {
    Only(Option<LogTopic>),
    Find,
    Copy,
    Older,
}

/// What the search looks for.
#[derive(Component)]
pub struct LogWords;

/// Shown while the search is open.
#[derive(Component)]
pub struct LogFindRow;

/// The copy button's label, and until when it says how that went.
#[derive(Component, Default)]
pub struct CopyLabel(f32);

/// A small button for the bar: there are six of them on 264 px.
fn bar_button<'a>(p: &'a mut ChildSpawnerCommands, f: &UiFonts, label: &str, button: LogButton) -> EntityCommands<'a> {
    let mut b = p.spawn((
        Button,
        Node {
            padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..default()
        },
        BackgroundColor(theme::FIELD_BG),
        BorderColor::all(Color::NONE),
        HoverTint::new(theme::FIELD_BG),
        button,
    ));
    let text = (Text::new(label), f.tf(12.0), TextColor(theme::text_secondary()), TextLayout::no_wrap(), Pickable::IGNORE);
    match button {
        LogButton::Copy => b.with_child((text, CopyLabel::default())),
        _ => b.with_child(text),
    };
    b
}

/// What the log is cut down to, and finding and copying what is in it.
pub(super) fn spawn_log_bar(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let row = Node { column_gap: Val::Px(3.0), flex_shrink: 0.0, align_items: AlignItems::Center, ..default() };
    p.spawn(row.clone()).with_children(|r| {
        let topics = [
            ("All", None),
            ("Plays", Some(LogTopic::Plays)),
            ("Damage", Some(LogTopic::Damage)),
            ("Chat", Some(LogTopic::Chat)),
        ];
        for (label, about) in topics {
            bar_button(r, f, label, LogButton::Only(about)).insert(Pick(about.is_none()));
        }
        r.spawn(Node { flex_grow: 1.0, ..default() });
        bar_button(r, f, "Find", LogButton::Find).insert(Pick(false));
        bar_button(r, f, "Copy", LogButton::Copy);
    });
    p.spawn((Node { display: Display::None, ..row }, LogFindRow)).with_children(|r| {
        let field = TextField { text: String::new(), hint: "A card, a player, a word", max: 60, accepts: |c| !c.is_control() };
        with_node(text_field(r, f, field, LogWords), |mut n| n.padding = UiRect::axes(Val::Px(8.0), Val::Px(4.0)));
    });
}

/// Under the oldest line drawn, when there are older ones.
pub(super) fn spawn_older_button(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    with_node(bar_button(p, f, "Show older lines", LogButton::Older), |mut n| {
        n.display = Display::None;
        n.flex_shrink = 0.0;
        n.justify_content = JustifyContent::Center;
        n.margin = UiRect::top(Val::Px(4.0));
    });
}

/// The bar's buttons, and the search's field.
pub fn press_log_buttons(
    presses: Query<(&Interaction, &LogButton), Changed<Interaction>>,
    log: Res<GameLog>,
    time: Res<Time>,
    mut view: ResMut<LogView>,
    mut fields: Query<(Entity, &mut TextField), With<LogWords>>,
    mut focus: ResMut<FieldFocus>,
    mut clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
    mut copy: Query<(&mut Text, &mut CopyLabel)>,
) {
    let mut next = view.clone();
    let pressed = presses.iter().filter(|(i, _)| **i == Interaction::Pressed).map(|(_, b)| *b);
    for button in pressed {
        match button {
            LogButton::Only(about) => (next.about, next.more) = (about, 0),
            LogButton::Find => {
                next.finding = !next.finding;
                for (e, mut field) in &mut fields {
                    if next.finding {
                        focus.0 = Some(e);
                    } else {
                        field.text.clear();
                    }
                }
            }
            LogButton::Older => next.more += LINES,
            LogButton::Copy => {
                let (mut lines, _) = view.lines(&log, usize::MAX);
                lines.reverse();
                let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
                let done = clipboard.as_mut().is_some_and(|c| c.set_text(text).is_ok());
                for (mut label, mut until) in &mut copy {
                    label.0 = if done { "Done" } else { "Can't" }.into();
                    until.0 = time.elapsed_secs() + 1.5;
                }
            }
        }
    }
    if let Ok((_, field)) = fields.single() {
        let words = field.text.trim().to_lowercase();
        if next.words != words {
            (next.words, next.more) = (words, 0);
        }
    }
    if *view != next {
        *view = next;
    }
    for (mut label, until) in &mut copy {
        if time.elapsed_secs() > until.0 {
            set_text(&mut label, "Copy");
        }
    }
}

/// Show on the bar what is picked, with the search's row under it.
pub fn draw_log_bar(
    view: Res<LogView>,
    mut picks: Query<(&LogButton, &mut Pick)>,
    mut find: Query<&mut Node, With<LogFindRow>>,
) {
    if !view.is_changed() {
        return;
    }
    for (button, mut pick) in &mut picks {
        pick.set_if_neq(Pick(match button {
            LogButton::Only(about) => view.about == *about,
            _ => view.finding,
        }));
    }
    for mut node in &mut find {
        show(&mut node, view.finding);
    }
}

pub fn draw_log(
    mut commands: Commands,
    log: Res<GameLog>,
    mut view: ResMut<LogView>,
    ui_fonts: Res<UiFonts>,
    panel_q: Query<(Entity, Ref<GameLogPanel>)>,
    mut rows: Query<(Entity, &LogRow, &mut Text, &mut TextColor)>,
    mut empty_hint: Query<(&mut Text, &mut Node), (With<LogEmptyHint>, Without<LogRow>)>,
    mut older: Query<(&LogButton, &mut Node), Without<LogEmptyHint>>,
    mut area: Query<(&mut ScrollPosition, &mut KeepPlace), With<GameLogScroll>>,
    mut drawn: Local<LogView>,
) {
    let Ok((panel, new)) = panel_q.single() else { return };
    if new.is_added() {
        // Another match, with an empty field.
        *view = LogView::default();
        *drawn = LogView::default();
    }
    if !(log.is_changed() || view.is_changed()) {
        return;
    }
    let Ok((mut scroll, mut place)) = area.single_mut() else { return };
    // Other lines: from the newest again.
    let other = (view.about, &view.words) != (drawn.about, &drawn.words);
    if other {
        scroll.y = 0.0;
    }
    let (lines, more) = view.lines(&log, LINES + view.more);

    // Rows are keyed by the entry's push order and only touched where the log
    // moved: a new entry adds a row at the top, an evicted or cleared one
    // loses its row, and a coalesced repeat rewrites its own text. The log
    // used to be torn down and rebuilt — 200 text rows shaped again — on
    // every change, which during a bot's turn is several times a second.
    let entries: HashMap<u64, &LogEntry> = lines.iter().map(|e| (e.seq(), *e)).collect();
    let mut shown = HashSet::new();
    for (row_entity, row, mut text, mut color) in &mut rows {
        match entries.get(&row.0) {
            // Which of these a line comes between is not worth finding out.
            Some(entry) if !other => {
                shown.insert(row.0);
                set_text(&mut text, &entry.text);
                color.set_if_neq(TextColor(entry.color));
            }
            _ => commands.entity(row_entity).despawn(),
        }
    }
    // New entries are newer than every shown row, so they go on top, newest
    // first; older ones asked for go on at the bottom.
    let newest = shown.iter().max().copied();
    let (mut fresh, mut old) = (Vec::new(), Vec::new());
    for entry in lines.iter().filter(|e| !shown.contains(&e.seq())) {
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
        if newest.is_none_or(|n| entry.seq() > n) { &mut fresh } else { &mut old }.push(row.id());
    }
    commands.entity(panel).insert_children(0, &fresh).add_children(&old);

    if !fresh.is_empty() && !other {
        place.added += 1;
        // Someone reading further down keeps the lines they are at.
        if scroll.y > 0.0 && more {
            view.bypass_change_detection().more += fresh.len();
        }
    }
    for (mut hint, mut node) in &mut empty_hint {
        show(&mut node, lines.is_empty());
        set_text(&mut hint, if log.entries.is_empty() { "Game log: nothing yet" } else { "No lines like that" });
    }
    for (button, mut node) in &mut older {
        if *button == LogButton::Older {
            show(&mut node, more);
        }
    }
    drawn.clone_from(&view);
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
///
/// The recap of the others' turns goes between the two (`systems::recap`).
pub fn position_log_below_opponents(
    panel_q: Query<&bevy::ui::ComputedNode, With<OpponentStatusPanel>>,
    mut recap_q: Query<
        (&bevy::ui::ComputedNode, &mut Node),
        (With<crate::systems::recap::RecapPanel>, Without<GameLogOuterPanel>, Without<GameLogStub>, Without<crate::lesson::panel::LessonPanel>),
    >,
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
    let mut top = 10.0 + panel_h + 8.0;
    if let Ok((recap, mut node)) = recap_q.single_mut() {
        if node.top != Val::Px(top) {
            node.top = Val::Px(top);
        }
        top += recap.size().y * recap.inverse_scale_factor() + 8.0;
    }
    let target = Val::Px(top);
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
    stub: Query<&Interaction, (Changed<Interaction>, With<GameLogStub>)>,
    lesson: Res<crate::lesson::Lesson>,
    mut collapsed: ResMut<GameLogCollapsed>,
    mut log_q: Query<&mut Node, (With<GameLogOuterPanel>, Without<GameLogStub>)>,
    mut stub_q: Query<&mut Node, (With<GameLogStub>, Without<GameLogOuterPanel>)>,
) {
    let key = !text_input.typing() && binds.just_pressed(&keyboard, crate::keybinds::Action::ToggleLog);
    let clicked = stub.iter().any(|i| *i == Interaction::Pressed);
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
    use super::*;
    use crabomination::card::{CardId, CounterType};
    use crabomination::catalog;
    use crabomination::game::{GameAction, TurnStep};
    use crabomination::net::GameEventWire as E;

    fn log() -> GameLog {
        let mut log = GameLog::default();
        let event = |log: &mut GameLog, text: &str, about| log.push_event_with_card(text, Color::WHITE, None, about);
        log.push_divider("Turn 1");
        event(&mut log, "Ann plays Mountain", LogTopic::Plays);
        log.push_divider("Turn 2");
        event(&mut log, "Bob draws a card", LogTopic::Other);
        log.push_divider("Turn 3");
        event(&mut log, "Ann casts Lightning Bolt", LogTopic::Plays);
        event(&mut log, "Bob takes 3 damage", LogTopic::Damage);
        log.push_chat("Bob", "that lightning again");
        log
    }

    fn shown(view: &LogView, most: usize) -> Vec<String> {
        view.lines(&log(), most).0.iter().map(|l| l.text.clone()).collect()
    }

    #[test]
    fn the_log_is_cut_down_to_a_topic_and_to_words() {
        assert_eq!(shown(&LogView::default(), 99).len(), 8, "all of it, a turn with nothing in it too");
        let plays = LogView { about: Some(LogTopic::Plays), ..default() };
        let all = ["Ann casts Lightning Bolt", "Turn 3", "Ann plays Mountain", "Turn 1"];
        assert_eq!(shown(&plays, 99), all, "newest first, under their turns, without the turn that has none");
        let found = LogView { words: "lightning".into(), ..default() };
        assert_eq!(shown(&found, 99), ["💬 Bob: that lightning again", "Ann casts Lightning Bolt", "Turn 3"]);
        let both = LogView { about: Some(LogTopic::Chat), ..found };
        assert_eq!(shown(&both, 99), ["💬 Bob: that lightning again", "Turn 3"]);
    }

    #[test]
    fn only_so_many_lines_are_drawn_until_more_are_asked_for() {
        let (view, log) = (LogView::default(), log());
        let (lines, more) = view.lines(&log, 3);
        assert!(more && lines.len() == 3 && lines[0].text.starts_with("💬"));
        let (lines, more) = view.lines(&log, 8);
        assert!(!more && lines.len() == 8);
    }

    /// The player called "You" is spoken to, and a card named "You …" isn't.
    #[test]
    fn a_line_about_you_is_in_the_second_person() {
        let name = |_: CardId| "You See a Guard".to_string();
        let pn = |s: usize| if s == 0 { YOU.to_string() } else { "Bob".to_string() };
        let say = |e: E| in_second_person(&e.fmt_for_log(&name, &pn));
        assert_eq!(say(E::ColorlessManaAdded { player: 0, source: None }), "You added colorless mana");
        assert_eq!(say(E::CardLeftGraveyard { player: 0, card_id: CardId(1) }), "You See a Guard left your graveyard");
        assert_eq!(say(E::PlayerSearchedLibrary { player: 0 }), "You searched your library");
        assert_eq!(say(E::PlayerSearchedLibrary { player: 1 }), "Bob searched their library");
        assert_eq!(say(E::GameOver { winner: Some(0) }), "Game over — You win");
        assert_eq!(say(E::PlayerBecameTarget { player: 1, caster: 0 }), "Bob targeted by you");
        assert_eq!(say(E::TurnStarted { player: 0, turn: 3 }), "Turn 3 — You");
    }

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
    fn every_line_that_names_a_card_previews_it() {
        let id = CardId(7);
        for ev in [E::SpellCountered { card_id: id, player: 0 }, E::PermanentExiled { card_id: id }, E::TokenCreated { card_id: id }] {
            assert_eq!(event_primary_card(&ev), Some(id), "{ev:?}");
        }
        assert_eq!(event_primary_card(&E::CoinFlipWon { player: 0 }), None);
    }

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
