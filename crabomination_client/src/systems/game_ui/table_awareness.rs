//! Multiplayer table awareness: the HUD pieces a four-seat Commander pod
//! needs that a 1v1 table never did.
//!
//! * **Opponent summaries** — each opponent row leads with a large life
//!   total, a compact hand / library count, and one-click graveyard and
//!   exile counts that open the zone browsers filtered to that seat.
//! * **Eliminated seats** — a row for a player who has left the game
//!   (CR 104.3 / 800.4a) collapses to a dimmed "☠ OUT" summary.
//! * **Turn order** — a "▶ You → Bob → Carol → Dave" strip over the
//!   opponent rows, the active seat highlighted, eliminated seats struck.
//! * **Attack targets** — while the viewer builds an attack, a summary
//!   ("Bob ← Grizzly Bears, Llanowar Elves") sits over the confirm button,
//!   and a seat-coloured label floats over each player being attacked (the
//!   plan's defenders, or the declared attack's once it is in).
//!
//! The opponent row itself is still built by `update_opponent_stats_rows`;
//! this module provides the pieces it spawns plus its own systems, bundled
//! as [`TableAwarenessPlugin`].

use bevy::prelude::*;
use crate::card::Table;
use crate::ui_button::{Button, Interaction};
use crabomination::card::CardId;
use crabomination::game::{AttackTarget, TurnStep};
use crabomination::net::{ClientView, PlayerView};

use super::player_stats::{hand_chip_label, life_badge_style, LOW_LIBRARY_WARN};
pub(crate) use super::player_stats::seat_color;
use super::InGameRoot;
use crate::net_plugin::CurrentView;
use crate::theme::{self, UiFonts};
use crate::MainCamera;

pub struct TableAwarenessPlugin;

impl Plugin for TableAwarenessPlugin {
    fn build(&self, app: &mut App) {
        use crate::menu::AppState;
        app.add_systems(OnEnter(AppState::InGame), setup_attack_summary_panel)
            .add_systems(
                Update,
                (
                    handle_opponent_zone_chips,
                    update_attack_summary_panel,
                    place_attack_summary_above_hand,
                    sync_attack_target_labels,
                )
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                crate::systems::gizmos::draw_declared_attack_arrows
                    .after(crate::systems::animate::animate_combat_lurch)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

// ── Pure helpers ──────────────────────────────────────────────────────────────

/// The seat's display name from the viewer's side of the table: "You" for
/// the viewer, the player's name otherwise (seat number as a fallback).
pub(crate) fn seat_label(players: &[PlayerView], viewer: usize, seat: usize) -> String {
    if seat == viewer {
        return "You".to_string();
    }
    players
        .iter()
        .find(|p| p.seat == seat)
        .map(|p| short_name(&p.name))
        .unwrap_or_else(|| format!("Seat {seat}"))
}

/// The longest name the table shows whole.
const NAME_CHARS: usize = 18;

/// `name` as the table shows it, where it is one of many on a line: a bot
/// without the deck its name ends in ("Bot 2: Kamahl, Heart of Krosa and
/// Toggo, Goblin Weaponsmith (RG)" is "Bot 2"), anyone else cut to
/// [`NAME_CHARS`]. Whole, a pod's bots made its rows twice the width the
/// camera fit keeps for them, over the table and the turn line.
pub(crate) fn short_name(name: &str) -> String {
    let name = crabomination::net::without_deck(name);
    if name.chars().count() <= NAME_CHARS {
        return name.to_string();
    }
    let cut: String = name.chars().take(NAME_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Large life readout: the total, with the change from the starting total
/// as a compact suffix (Speaker of the Heavens / commander-damage context).
pub(super) fn big_life_label(life: i32, starting_life: i32) -> String {
    match life - starting_life {
        0 => format!("\u{2665} {life}"),
        d if d > 0 => format!("\u{2665} {life} +{d}"),
        d => format!("\u{2665} {life} {d}"),
    }
}

/// One compact chip for the two hidden-zone counts a table scans for:
/// hand (with the max-hand-size cap when it matters) and library.
pub(super) fn vitals_label(hand: usize, max_hand_size: Option<usize>, library: usize) -> String {
    format!("{}  ▤ {library}", hand_chip_label(hand, max_hand_size))
}

/// "☠ OUT" plus the loss cause when the engine reports one (CR 104.3).
pub(super) fn eliminated_label(reason: Option<&str>) -> String {
    match reason {
        Some(r) if !r.is_empty() => format!("☠ OUT · {r}"),
        _ => "☠ OUT".to_string(),
    }
}

/// One seat of the turn-order strip.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TurnOrderEntry {
    pub seat: usize,
    pub label: String,
    pub active: bool,
    pub eliminated: bool,
}

/// Seats in turn order (ascending seat, wrapping, or descending while the
/// order is `reversed` — the engine's `next_alive_seat` rotation), starting
/// at the viewer so the strip reads "You → next → …". Eliminated seats stay
/// in (struck through by the
/// renderer) so the table's shape doesn't jump when someone dies.
pub(super) fn turn_order_entries(
    seats: &[(usize, String, bool)],
    viewer: usize,
    active: usize,
    reversed: bool,
) -> Vec<TurnOrderEntry> {
    let mut sorted: Vec<&(usize, String, bool)> = seats.iter().collect();
    sorted.sort_by_key(|(s, ..)| *s);
    // Aeon Engine: the turn passes the other way round the table.
    if reversed {
        sorted.reverse();
    }
    let start = sorted.iter().position(|(s, ..)| *s == viewer).unwrap_or(0);
    sorted.rotate_left(start);
    sorted
        .into_iter()
        .map(|(seat, name, eliminated)| TurnOrderEntry {
            seat: *seat,
            label: if *seat == viewer { "You".to_string() } else { name.clone() },
            active: *seat == active,
            eliminated: *eliminated,
        })
        .collect()
}

/// The same where partners take their turn together (CR 805): one entry for each team.
/// Who is out isn't named beside those who aren't.
fn by_team(entries: Vec<TurnOrderEntry>, partners: impl Fn(usize, usize) -> bool) -> Vec<TurnOrderEntry> {
    let mut teams: Vec<TurnOrderEntry> = Vec::new();
    for one in entries {
        match teams.iter_mut().find(|team| partners(team.seat, one.seat)) {
            Some(team) if one.eliminated && !team.eliminated => {}
            Some(team) if team.eliminated && !one.eliminated => *team = one,
            Some(team) => {
                team.label = format!("{} & {}", team.label, one.label);
                team.active |= one.active;
            }
            None => teams.push(one),
        }
    }
    teams
}

/// Plain-text rendering of the turn-order strip (the HUD renders the same
/// entries as coloured nodes; this is the shape it reads as).
#[cfg(test)]
pub(super) fn turn_order_text(entries: &[TurnOrderEntry]) -> String {
    entries
        .iter()
        .map(|e| {
            let mark = if e.active { "▶ " } else if e.eliminated { "☠ " } else { "" };
            format!("{mark}{}", e.label)
        })
        .collect::<Vec<_>>()
        .join(" → ")
}

/// Attackers grouped under one attack target, for the pre-confirm summary.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AttackGroup {
    /// The defending seat, when known (drives the colour).
    pub defender: Option<usize>,
    /// "Bob", or "Jace (Bob)" for a planeswalker / battle.
    pub target: String,
    pub attackers: Vec<String>,
}

/// Group a planned (or declared) attack by target, in order of first
/// appearance, naming each attacker. `defender_of` resolves the defending
/// seat of a target; `target_name` names a planeswalker / battle.
pub(super) fn attack_groups(
    plan: &[(CardId, AttackTarget)],
    card_name: impl Fn(CardId) -> String,
    defender_of: impl Fn(AttackTarget) -> Option<usize>,
    seat_name: impl Fn(usize) -> String,
) -> Vec<AttackGroup> {
    let mut groups: Vec<(AttackTarget, AttackGroup)> = Vec::new();
    for (attacker, target) in plan {
        let name = card_name(*attacker);
        if let Some((_, g)) = groups.iter_mut().find(|(t, _)| t == target) {
            g.attackers.push(name);
            continue;
        }
        let defender = defender_of(*target);
        let label = match target {
            AttackTarget::Player(seat) => seat_name(*seat),
            AttackTarget::Planeswalker(id) | AttackTarget::Battle(id) => match defender {
                Some(d) => format!("{} ({})", card_name(*id), seat_name(d)),
                None => card_name(*id),
            },
        };
        groups.push((
            *target,
            AttackGroup { defender, target: label, attackers: vec![name] },
        ));
    }
    groups.into_iter().map(|(_, g)| g).collect()
}

/// "Attacking: Bob ← Grizzly Bears, Llanowar Elves; Carol ← Wolf".
#[cfg(test)]
pub(super) fn attack_summary_text(groups: &[AttackGroup]) -> String {
    let body = groups
        .iter()
        .map(|g| format!("{} ← {}", g.target, g.attackers.join(", ")))
        .collect::<Vec<_>>()
        .join("; ");
    format!("Attacking: {body}")
}

/// Per defending seat, how many creatures are (or are planned to be)
/// attacking it or its permanents — the floating labels' counts, in seat
/// order.
pub(super) fn defender_counts(defenders: impl IntoIterator<Item = usize>) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for d in defenders {
        match out.iter_mut().find(|(s, _)| *s == d) {
            Some((_, n)) => *n += 1,
            None => out.push((d, 1)),
        }
    }
    out.sort_by_key(|(s, _)| *s);
    out
}

/// Defending seat of an attack target as the client can see it: the player
/// itself, a planeswalker's controller. A battle's protector isn't in the
/// view, so a planned battle attack resolves to `None` (declared attacks
/// carry the engine's `defending_player`).
pub(crate) fn plan_defender(cv: &ClientView, target: AttackTarget) -> Option<usize> {
    match target {
        AttackTarget::Player(s) => Some(s),
        AttackTarget::Planeswalker(id) => {
            cv.battlefield.iter().find(|c| c.id == id).map(|c| c.controller)
        }
        // CR 508.4 — a battle is defended by its protector.
        AttackTarget::Battle(id) => {
            cv.battlefield.iter().find(|c| c.id == id).and_then(|c| c.protected_by)
        }
    }
}

/// True while the viewer has attackers to declare: their DeclareAttackers
/// step, holding priority, and nothing attacking yet. Once the attack is in,
/// the rest of the step is an ordinary response window (CR 508.2); picking
/// went on through it, offering the creatures held back another attack.
pub(crate) fn planning_attack(cv: &ClientView) -> bool {
    cv.step == TurnStep::DeclareAttackers
        && cv.declares_attacks(cv.your_seat)
        && cv.you_act()
        && !cv.battlefield.iter().any(|c| c.attacking)
}

// ── Opponent summary (spawned into each opponent row) ────────────────────────

/// Which zone an [`OpponentZoneChip`] opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneKind {
    Graveyard,
    Exile,
}

/// Clickable graveyard / exile count on an opponent row. A `Button` of its
/// own, so a click opens the browser instead of falling through to the
/// row's player-targeting hit-region.
#[derive(Component, Clone, Copy)]
pub struct OpponentZoneChip {
    pub seat: usize,
    pub zone: ZoneKind,
}

fn spawn_text_chip(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    text: String,
    size: f32,
    bg: Color,
    fg: Color,
) -> Entity {
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(bg),
            Pickable::IGNORE,
        ))
        .with_children(|chip| {
            chip.spawn((Text::new(text), ui_fonts.tf(size), TextColor(fg), Pickable::IGNORE));
        })
        .id()
}

/// Whether `seat` is on the play: it took the first turn, or its team did if
/// teams take their turns together (CR 103.8b).
pub fn on_the_play(cv: &ClientView, seat: usize) -> bool {
    let team = |seat: usize| cv.players.iter().find(|p| p.seat == seat).map(|p| p.team);
    seat == cv.starting_player || cv.shared_team_turns && team(seat) == team(cv.starting_player)
}

/// "Team A", "Team B", … for `seat` in a team format (Two-Headed Giant,
/// Star, Emperor): teammates share the label. `None` in free-for-all, where
/// every team is one seat and a label would only repeat the seat. There is
/// just one archenemy, whom everyone else is against.
pub(crate) fn team_label(cv: &ClientView, seat: usize) -> Option<String> {
    if let Some(archenemy) = &cv.archenemy {
        return (archenemy.seat == seat).then(|| "Archenemy".to_string());
    }
    // All the others are against it.
    if let Some(horde) = &cv.horde {
        return (horde.seat == seat).then(|| horde.army.clone());
    }
    // In Kingdoms they have a role, where it is known.
    if cv.players.iter().any(|p| p.role.is_some()) {
        return cv.players.iter().find(|p| p.seat == seat)?.role.map(|role| role.label().to_string());
    }
    let mut teams: Vec<usize> = cv.players.iter().map(|p| p.team).collect();
    teams.sort_unstable();
    let shared = teams.windows(2).any(|w| w[0] == w[1]);
    teams.dedup();
    if !shared {
        return None;
    }
    let player = cv.players.iter().find(|p| p.seat == seat)?;
    let index = teams.iter().position(|&t| t == player.team)?;
    let emperor = if player.emperor { " emperor" } else { "" };
    Some(format!("Team {}{emperor}", (b'A' + (index % 26) as u8) as char))
}

/// Spawn a player's badge, `size` wide: the portrait they picked in an edge of
/// their seat's colour, or else their initial on that colour. It leads their
/// row, so that they are known at a glance.
pub(super) fn spawn_avatar(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    seat: usize,
    name: &str,
    portrait: Option<&ImageNode>,
    size: f32,
) {
    let initial = name.chars().next().map_or('?', |c| c.to_ascii_uppercase());
    let mut badge = spawn_badge(parent, ui_fonts, seat_color(seat), portrait.is_none().then_some(initial), size);
    if let Some(portrait) = portrait {
        badge.insert((portrait.clone(), BorderColor::all(seat_color(seat))));
    }
}

fn spawn_badge<'a>(
    parent: &'a mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    bg: Color,
    sign: Option<char>,
    size: f32,
) -> EntityCommands<'a> {
    let mut badge = parent.spawn((
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(5.0)),
            ..default()
        },
        BackgroundColor(bg),
        Pickable::IGNORE,
    ));
    if let Some(sign) = sign {
        badge.with_child((
            Text::new(sign.to_string()),
            ui_fonts.tf(16.0),
            TextColor(Color::srgb(0.08, 0.08, 0.10)),
            Pickable::IGNORE,
        ));
    }
    badge
}

fn spawn_zone_chip(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    seat: usize,
    zone: ZoneKind,
    count: usize,
) {
    let (glyph, bg, tip) = match zone {
        ZoneKind::Graveyard => ("✟", Color::srgba(0.16, 0.16, 0.16, 1.0), "Graveyard: click to look through it"),
        ZoneKind::Exile => ("⌧", Color::srgba(0.20, 0.16, 0.26, 1.0), "Exile: click to look through it"),
    };
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(bg),
            crate::systems::hover_tip::HoverTip::new(tip),
            theme::HoverTint::new(bg),
            Button,
            OpponentZoneChip { seat, zone },
        ))
        .with_children(|chip| {
            chip.spawn((
                Text::new(format!("{glyph} {count}")),
                ui_fonts.tf(12.0),
                TextColor(theme::text_secondary()),
                Pickable::IGNORE,
            ));
        });
}

/// Background of an opponent row: dimmed for an eliminated seat.
pub(super) fn opponent_row_bg(eliminated: bool) -> Color {
    if eliminated { Color::srgba(0.0, 0.0, 0.0, 0.45) } else { Color::NONE }
}

/// Spawn the leading summary of an opponent row: avatar, name (▶ while it's
/// their turn), a large life total, compact hand / library counts, and
/// clickable graveyard / exile counts. For an eliminated seat it spawns a
/// dimmed "☠ OUT" summary instead and returns `true` — the caller skips the
/// rest of the row, since none of that seat's state matters any more.
pub(super) fn spawn_opponent_summary(
    row: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    ticker: &super::life_ticker::LifeTicker,
    portraits: &crate::looks::Portraits,
    p: &PlayerView,
    cv: &ClientView,
) -> bool {
    if p.eliminated {
        _ = spawn_badge(row, ui_fonts, Color::srgba(0.25, 0.25, 0.28, 0.9), Some('☠'), 28.0);
        spawn_text_chip(
            row,
            ui_fonts,
            short_name(&p.name),
            13.0,
            Color::srgba(0.14, 0.14, 0.16, 1.0),
            theme::text_muted(),
        );
        spawn_text_chip(
            row,
            ui_fonts,
            eliminated_label(p.loss_reason.as_deref()),
            13.0,
            Color::srgba(0.30, 0.08, 0.08, 1.0),
            theme::text_danger(),
        );
        return true;
    }
    spawn_avatar(row, ui_fonts, p.seat, &p.name, portraits.of(p.seat), 32.0);
    let active = cv.has_turn(p.seat);
    let (name_bg, name_fg) = if active {
        (Color::srgba(0.36, 0.28, 0.10, 1.0), theme::ACCENT_GOLD)
    } else {
        (Color::srgba(0.18, 0.22, 0.34, 1.0), theme::TEXT_INFO)
    };
    let short = short_name(&p.name);
    let shortened = short != p.name;
    let name = if active { format!("▶ {short}") } else { short };
    let chip = spawn_text_chip(row, ui_fonts, name, 13.0, name_bg, name_fg);
    let style = crabomination::characters::style_of(&p.name);
    if shortened || style.is_some() {
        let tip = style.map_or_else(|| p.name.clone(), |style| format!("{}\n{}: {}", p.name, style.label(), style.about()));
        row.commands().entity(chip).insert(crate::systems::hover_tip::HoverTip::new(tip));
    }
    if let Some(team) = team_label(cv, p.seat) {
        let chip = spawn_text_chip(row, ui_fonts, team, 12.0, theme::chip_info(), theme::text_body());
        if let Some(role) = p.role {
            row.commands().entity(chip).insert(crate::systems::hover_tip::HoverTip::new(role.goal()));
        }
    }
    if let Some(horde) = cv.horde.as_ref().filter(|horde| horde.seat == p.seat) {
        spawn_text_chip(row, ui_fonts, super::player_stats::horde_line(horde), 12.0, theme::chip_info(), theme::text_body());
    }
    let (life_bg, life_fg) = life_badge_style(p.life);
    let readout = super::life_ticker::LifeReadout {
        seat: p.seat,
        starting: p.starting_life,
        style: super::life_ticker::LifeStyle::Row,
        ink: life_fg,
    };
    row.spawn((
        Node {
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(Val::Px(4.0)),
            ..default()
        },
        BackgroundColor(life_bg),
        Pickable::IGNORE,
        crate::systems::hover_tip::HoverTip(format!("Life {} (started at {})", p.life, p.starting_life)),
    ))
    .with_children(|chip| {
        chip.spawn(super::life_ticker::readout_text(ticker, readout, p.life, ui_fonts, 22.0));
    });
    let vitals_bg = if p.library.size <= LOW_LIBRARY_WARN {
        Color::srgba(0.40, 0.26, 0.10, 1.0)
    } else {
        Color::srgba(0.18, 0.24, 0.20, 1.0)
    };
    let vitals = spawn_text_chip(
        row,
        ui_fonts,
        vitals_label(p.hand.len(), p.max_hand_size, p.library.size),
        12.0,
        vitals_bg,
        theme::TEXT_PRIMARY,
    );
    row.commands().entity(vitals).insert(crate::systems::hover_tip::HoverTip::new(
        "Cards in hand (/ maximum hand size) · cards left in library",
    ));
    spawn_zone_chip(row, ui_fonts, p.seat, ZoneKind::Graveyard, p.graveyard.len());
    let exiled = cv.exile.iter().filter(|c| c.owner == p.seat).count();
    spawn_zone_chip(row, ui_fonts, p.seat, ZoneKind::Exile, exiled);
    false
}

/// Spawn the turn-order strip ("▶ You → Bob → Carol → Dave", or "▶ You &
/// Bob → Carol & Dave" for teams) as a row of
/// seat-coloured names. Pods only — in 1v1 the turn text says it all.
pub(super) fn spawn_turn_order_strip(
    col: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    cv: &ClientView,
    width: f32,
) {
    if cv.players.len() <= 2 {
        return;
    }
    let seats: Vec<(usize, String, bool)> =
        cv.players.iter().map(|p| (p.seat, short_name(&p.name), p.eliminated)).collect();
    let mut entries = turn_order_entries(&seats, cv.your_seat, cv.active_player, cv.turn_order_reversed);
    if cv.shared_team_turns {
        entries = by_team(entries, |a, b| cv.same_team(a, b));
    }
    col.spawn((
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(4.0),
            flex_wrap: FlexWrap::Wrap,
            max_width: Val::Px(width),
            min_height: Val::Px(20.0),
            padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|strip| {
        strip.spawn((
            Text::new("Turn order"),
            ui_fonts.tf(12.0),
            TextColor(theme::text_muted()),
            Pickable::IGNORE,
        ));
        for (i, e) in entries.iter().enumerate() {
            if i > 0 {
                strip.spawn((
                    Text::new("→"),
                    ui_fonts.tf(12.0),
                    TextColor(theme::text_muted()),
                    Pickable::IGNORE,
                ));
            }
            let (text, fg, bg) = if e.active {
                (format!("▶ {}", e.label), theme::TEXT_PRIMARY, Color::srgba(0.42, 0.32, 0.10, 1.0))
            } else if e.eliminated {
                (format!("☠ {}", e.label), theme::text_muted(), Color::NONE)
            } else {
                (e.label.clone(), seat_color(e.seat), Color::NONE)
            };
            strip
                .spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    Pickable::IGNORE,
                ))
                .with_children(|n| {
                    n.spawn((Text::new(text), ui_fonts.tf(12.0), TextColor(fg), Pickable::IGNORE));
                });
        }
    });
}

/// Open the graveyard browser on that seat's graveyard, or the exile
/// browser filtered to the cards that seat owns.
pub fn handle_opponent_zone_chips(
    chips: Query<(&Interaction, &OpponentZoneChip), Changed<Interaction>>,
    mut graveyard: ResMut<crate::game::GraveyardBrowserState>,
    mut exile: ResMut<crate::game::ExileBrowserState>,
) {
    for (interaction, chip) in &chips {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match chip.zone {
            ZoneKind::Graveyard => {
                graveyard.open = true;
                graveyard.owner = chip.seat;
            }
            ZoneKind::Exile => {
                exile.open = true;
                exile.owner = Some(chip.seat);
            }
        }
        return;
    }
}

// ── Attack summary over the confirm button ───────────────────────────────────

#[derive(Component)]
pub struct AttackSummaryPanel;

#[derive(Component)]
pub struct AttackSummaryRows;

/// Bottom-centre panel over the hand
/// ([`place_attack_summary_above_hand`]). Hidden until the plan has an
/// attacker.
pub fn setup_attack_summary_panel(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(SUMMARY_BOTTOM),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            AttackSummaryPanel,
            InGameRoot,
            Pickable::IGNORE,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    row_gap: Val::Px(2.0),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(theme::hud_bg()),
                AttackSummaryRows,
                Pickable::IGNORE,
            ));
        });
}

/// Show "Attacking: Bob ← …" rows (one per target, in the defender's seat
/// colour) while the viewer's plan is non-empty.
pub fn update_attack_summary_panel(
    mut commands: Commands,
    view: Res<CurrentView>,
    attacking: Res<crate::game::AttackingState>,
    ui_fonts: Res<UiFonts>,
    card_names: Res<crate::game::CardNames>,
    mut panel_q: Query<&mut Node, With<AttackSummaryPanel>>,
    rows_q: Query<Entity, With<AttackSummaryRows>>,
    mut last: Local<Option<Vec<AttackGroup>>>,
) {
    let Ok(mut panel) = panel_q.single_mut() else { return };
    let groups = view.0.as_ref().and_then(|cv| {
        if !planning_attack(cv) || attacking.plan.is_empty() || cv.game_over.is_some() {
            return None;
        }
        let name = |id: CardId| {
            cv.battlefield
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| card_names.get(id))
        };
        Some(attack_groups(
            &attacking.plan,
            name,
            |t| plan_defender(cv, t),
            |s| seat_label(&cv.players, cv.your_seat, s),
        ))
    });
    let want = if groups.is_some() { Display::Flex } else { Display::None };
    if panel.display != want {
        panel.display = want;
    }
    if *last == groups {
        return;
    }
    *last = groups.clone();
    let Ok(rows) = rows_q.single() else { return };
    commands.entity(rows).despawn_children();
    let Some(groups) = groups else { return };
    commands.entity(rows).with_children(|col| {
        col.spawn((
            Text::new("Attacking:"),
            ui_fonts.tf(12.0),
            TextColor(theme::text_secondary()),
            Pickable::IGNORE,
        ));
        for g in &groups {
            let color = g.defender.map(seat_color).unwrap_or(theme::ACCENT_GOLD);
            col.spawn((
                Text::new(format!("{} ← {}", g.target, g.attackers.join(", "))),
                ui_fonts.tf(14.0),
                TextColor(color),
                Pickable::IGNORE,
            ));
        }
    });
}

/// The attack summary's `bottom` with no hand to clear.
const SUMMARY_BOTTOM: f32 = 140.0;
/// Gap between the hand's top edge and the attack summary.
const ABOVE_HAND_GAP: f32 = 10.0;

/// The attack summary's `bottom` (UI px) that clears a hand whose highest
/// resting point is at `hand_top` (UI px from the top of a `window_h`-tall
/// window): never lower than [`SUMMARY_BOTTOM`], never past the middle of the
/// window.
fn summary_bottom(hand_top: Option<f32>, window_h: f32) -> f32 {
    let above_hand = hand_top.map_or(0.0, |top| window_h - top + ABOVE_HAND_GAP);
    above_hand.max(SUMMARY_BOTTOM).min((window_h * 0.5).max(SUMMARY_BOTTOM))
}

/// Keep the "Attacking: …" summary above the hand. It sat at a fixed `bottom`,
/// which is above the hand at 1280x720 but inside it at 1920x1080, where its
/// seat-coloured text ran over the card art. The hand's top is measured from
/// the cards' resting poses — a hovered card is lifted and is left out, so
/// pointing at the hand doesn't move the panel.
#[allow(clippy::type_complexity)]
pub fn place_attack_summary_above_hand(
    hand: Query<(&GlobalTransform, Has<crate::card::CardHovered>), (With<crate::card::HandCard>, Without<crate::card::StackCard>)>,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    ui_scale: Res<UiScale>,
    mut summary: Query<&mut Node, With<AttackSummaryPanel>>,
) {
    let Ok(mut summary) = summary.single_mut() else { return };
    if summary.display == Display::None {
        return;
    }
    let Ok((camera, cam_xform)) = camera_q.single() else { return };
    let Some(viewport) = camera.logical_viewport_size() else { return };
    let window_h = viewport.y / ui_scale.0;
    let top_edge = [-0.5, 0.0, 0.5].map(|x| Vec3::new(x * crate::card::CARD_WIDTH, crate::card::CARD_HEIGHT / 2.0, 0.0));
    let hand_top = hand
        .iter()
        .filter(|(_, hovered)| !hovered)
        .flat_map(|(gtf, _)| top_edge.map(|p| gtf.transform_point(p)))
        .filter_map(|world| theme::project_to_ui(camera, cam_xform, &ui_scale, world))
        .map(|v| v.y)
        .reduce(f32::min);
    // Whole pixels, so a card settling doesn't relay the panel out every
    // frame for a sub-pixel move.
    let bottom = Val::Px(summary_bottom(hand_top, window_h).round());
    if summary.bottom != bottom {
        summary.bottom = bottom;
    }
}

// ── Floating per-defender labels ─────────────────────────────────────────────

/// Screen-space label over a player being attacked; payload is the seat.
#[derive(Component)]
pub struct AttackTargetLabel(pub usize);

/// Defending seats and attacker counts to label right now: the viewer's plan
/// while they're building one, else the declared attack (from the engine's
/// `defending_player`), else nothing.
fn current_defenders(cv: &ClientView, attacking: &crate::game::AttackingState) -> Vec<(usize, usize)> {
    if planning_attack(cv) && !attacking.plan.is_empty() {
        return defender_counts(attacking.plan.iter().filter_map(|(_, t)| plan_defender(cv, *t)));
    }
    defender_counts(cv.battlefield.iter().filter(|c| c.attacking).filter_map(|c| c.defending_player))
}

/// Float a seat-coloured "⚔ Bob ← 2" label over each defending player's
/// table anchor — the spot the attack arrows point at — so in a pod it is
/// obvious which opponent each attack is aimed at.
#[allow(clippy::type_complexity)]
pub fn sync_attack_target_labels(
    mut commands: Commands,
    view: Res<CurrentView>,
    attacking: Res<crate::game::AttackingState>,
    ui_fonts: Res<UiFonts>,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    ui_scale: Res<UiScale>,
    mut labels: Query<(Entity, &AttackTargetLabel, &mut Node, &Children)>,
    mut texts: Query<&mut Text>,
) {
    let defenders = match &view.0 {
        // Pods only: in 1v1 there is one place an attack can go.
        Some(cv) if cv.game_over.is_none() && cv.players.len() > 2 => {
            current_defenders(cv, &attacking)
        }
        _ => Vec::new(),
    };
    let Some(cv) = &view.0 else {
        for (e, ..) in &labels {
            commands.entity(e).despawn();
        }
        return;
    };
    let Ok((camera, cam_xform)) = camera_q.single() else { return };
    let screen_pos = |seat: usize| -> Option<Vec2> {
        let mut anchor = crate::card::layout::player_hand_anchor(seat, Table::of(cv));
        anchor.y = 0.3;
        crate::theme::project_to_ui(camera, cam_xform, &ui_scale, anchor)
    };
    let text_for = |seat: usize, count: usize| {
        format!("⚔ {} ← {count}", seat_label(&cv.players, cv.your_seat, seat))
    };

    let mut seen: Vec<usize> = Vec::new();
    for (e, label, mut node, children) in &mut labels {
        let Some(&(_, count)) = defenders.iter().find(|(s, _)| *s == label.0) else {
            commands.entity(e).despawn();
            continue;
        };
        seen.push(label.0);
        match screen_pos(label.0) {
            Some(v) => {
                node.display = Display::Flex;
                node.left = Val::Px(v.x - 40.0);
                node.top = Val::Px(v.y - 14.0);
            }
            None => node.display = Display::None,
        }
        let want = text_for(label.0, count);
        for child in children.iter() {
            if let Ok(mut t) = texts.get_mut(child)
                && t.0 != want
            {
                t.0 = want.clone();
            }
        }
    }
    for (seat, count) in defenders {
        if seen.contains(&seat) {
            continue;
        }
        let Some(v) = screen_pos(seat) else { continue };
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(v.x - 40.0),
                    top: Val::Px(v.y - 14.0),
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(theme::hud_bg()),
                BorderColor::all(seat_color(seat)),
                GlobalZIndex(theme::layer::HUD),
                AttackTargetLabel(seat),
                InGameRoot,
                Pickable::IGNORE,
            ))
            .with_children(|l| {
                l.spawn((
                    Text::new(text_for(seat, count)),
                    ui_fonts.tf(14.0),
                    TextColor(seat_color(seat)),
                    Pickable::IGNORE,
                ));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The attack button rises to clear a tall hand, keeps its old place
    /// below a short one (or none), and never climbs past mid-window.
    #[test]
    fn the_attack_button_clears_the_hand() {
        assert_eq!(summary_bottom(None, 1080.0), SUMMARY_BOTTOM);
        assert_eq!(summary_bottom(Some(1000.0), 1080.0), SUMMARY_BOTTOM, "a low hand");
        assert_eq!(summary_bottom(Some(820.0), 1080.0), 1080.0 - 820.0 + ABOVE_HAND_GAP);
        assert_eq!(summary_bottom(Some(100.0), 1080.0), 540.0, "capped at mid-window");
    }

    /// Free-for-all seats get no team label; in a team format teammates
    /// share one, lettered in team order.
    #[test]
    fn team_labels_only_in_team_formats() {
        let state = crabomination::demo::build_commander_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        assert!(cv.players.iter().all(|p| team_label(&cv, p.seat).is_none()), "every seat its own team");
        for p in &mut cv.players {
            p.team = p.seat / 2; // 2HG: seats 0+1, 2+3
        }
        assert_eq!(team_label(&cv, 0).as_deref(), Some("Team A"));
        assert_eq!(team_label(&cv, 1).as_deref(), Some("Team A"));
        assert_eq!(team_label(&cv, 3).as_deref(), Some("Team B"));
        // The starting player's team is on the play with them.
        cv.starting_player = 1;
        assert_eq!([0, 1, 2, 3].map(|seat| on_the_play(&cv, seat)), [false, true, false, false]);
        cv.shared_team_turns = true;
        assert_eq!([0, 1, 2, 3].map(|seat| on_the_play(&cv, seat)), [true, true, false, false]);
    }

    #[test]
    fn big_life_label_shows_delta_from_start() {
        assert_eq!(big_life_label(40, 40), "\u{2665} 40");
        assert_eq!(big_life_label(33, 40), "\u{2665} 33 -7");
        assert_eq!(big_life_label(45, 40), "\u{2665} 45 +5");
    }

    #[test]
    fn vitals_label_is_hand_then_library() {
        assert_eq!(vitals_label(5, Some(7), 48), "✋ 5  ▤ 48");
        // The hand half keeps the cap vocabulary of the hand chip.
        assert_eq!(vitals_label(8, Some(7), 2), "✋ 8/7  ▤ 2");
        assert_eq!(vitals_label(3, None, 10), "✋ 3 ∞  ▤ 10");
    }

    #[test]
    fn eliminated_label_names_the_cause_when_known() {
        assert_eq!(eliminated_label(None), "☠ OUT");
        assert_eq!(eliminated_label(Some("")), "☠ OUT");
        assert_eq!(eliminated_label(Some("commander damage")), "☠ OUT · commander damage");
    }

    #[test]
    fn turn_order_starts_at_viewer_and_marks_active_and_dead() {
        let seats = vec![
            (2, "Carol".to_string(), false),
            (0, "Alice".to_string(), false),
            (3, "Dave".to_string(), true),
            (1, "Bob".to_string(), false),
        ];
        let entries = turn_order_entries(&seats, 1, 2, false);
        let order: Vec<usize> = entries.iter().map(|e| e.seat).collect();
        assert_eq!(order, vec![1, 2, 3, 0], "viewer first, then ascending with wrap");
        assert_eq!(entries[0].label, "You");
        assert!(entries[1].active && !entries[0].active);
        assert!(entries[2].eliminated);
        assert_eq!(turn_order_text(&entries), "You → ▶ Carol → ☠ Dave → Alice");
        // Aeon Engine turns the table's order round.
        let reversed = turn_order_entries(&seats, 1, 2, true);
        assert_eq!(turn_order_text(&reversed), "You → Alice → ☠ Dave → ▶ Carol");
        // A team's turn is one turn.
        let teams = |entries, of: [usize; 4]| turn_order_text(&by_team(entries, |a, b| of[a] == of[b]));
        assert_eq!(teams(entries.clone(), [0, 0, 1, 1]), "You & Alice → ▶ Carol");
        assert_eq!(teams(entries, [0, 1, 1, 0]), "▶ You & Carol → Alice");
    }

    #[test]
    fn attack_groups_collect_attackers_per_target_in_first_seen_order() {
        let plan = vec![
            (CardId(10), AttackTarget::Player(2)),
            (CardId(11), AttackTarget::Player(1)),
            (CardId(12), AttackTarget::Player(2)),
            (CardId(13), AttackTarget::Planeswalker(CardId(50))),
        ];
        let card_name = |id: CardId| match id.0 {
            10 => "Grizzly Bears".to_string(),
            11 => "Wolf".to_string(),
            12 => "Llanowar Elves".to_string(),
            13 => "Goblin".to_string(),
            50 => "Jace".to_string(),
            _ => "?".to_string(),
        };
        let defender = |t: AttackTarget| match t {
            AttackTarget::Player(s) => Some(s),
            AttackTarget::Planeswalker(_) => Some(3),
            AttackTarget::Battle(_) => None,
        };
        let seat_name = |s: usize| ["You", "Bob", "Carol", "Dave"][s].to_string();
        let groups = attack_groups(&plan, card_name, defender, seat_name);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].target, "Carol");
        assert_eq!(groups[0].defender, Some(2));
        assert_eq!(groups[0].attackers, vec!["Grizzly Bears", "Llanowar Elves"]);
        assert_eq!(groups[2].target, "Jace (Dave)");
        assert_eq!(
            attack_summary_text(&groups),
            "Attacking: Carol ← Grizzly Bears, Llanowar Elves; Bob ← Wolf; Jace (Dave) ← Goblin"
        );
    }

    #[test]
    fn defender_counts_tally_per_seat_sorted() {
        assert_eq!(defender_counts([3, 1, 3, 3]), vec![(1, 1), (3, 3)]);
        assert!(defender_counts(Vec::<usize>::new()).is_empty());
    }

    #[test]
    fn plan_defender_resolves_planeswalker_controller() {
        let cv = ClientView::default();
        assert_eq!(plan_defender(&cv, AttackTarget::Player(2)), Some(2));
        // Unknown planeswalker / battle (not in view) resolve to None.
        assert_eq!(plan_defender(&cv, AttackTarget::Planeswalker(CardId(9))), None);
        assert_eq!(plan_defender(&cv, AttackTarget::Battle(CardId(9))), None);
        // CR 508.4 — a battle in view is defended by its protector.
        let mut battle = crate::systems::counter_tooltip::tests::make_permanent_view(0, 0);
        battle.id = CardId(9);
        battle.protected_by = Some(3);
        let cv = ClientView { battlefield: vec![battle], ..ClientView::default() };
        assert_eq!(plan_defender(&cv, AttackTarget::Battle(CardId(9))), Some(3));
    }

    #[test]
    fn names_on_the_table_are_short() {
        assert_eq!(short_name("Bot 2: Kamahl, Heart of Krosa and Toggo, Goblin Weaponsmith (RG)"), "Bot 2");
        assert_eq!(short_name("Ann"), "Ann");
        assert_eq!(short_name("Bot 1"), "Bot 1");
        assert_eq!(short_name("Bot: the sequel"), "Bot: the sequel", "a person may be called anything");
        let long = short_name("Maximiliana von Habsburg");
        assert_eq!(long, "Maximiliana von H…");
        assert!(long.chars().count() <= NAME_CHARS);
    }
}
