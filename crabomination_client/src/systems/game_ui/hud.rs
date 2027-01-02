//! The in-game HUD: its marker components, the panels `setup_game_hud`
//! spawns, and the systems that keep the turn line and the panels' layout
//! current.

use super::*;
use crate::systems::hover_tip::HoverTip;

// ── Marker components ─────────────────────────────────────────────────────────

#[derive(Component)]
pub struct TurnInfoText;

/// The turn line's panel, top left.
#[derive(Component)]
pub struct TurnPanel;

/// Flex-row container that holds the viewer's stat chips (name, life,
/// hand, deck, graveyard). `update_player_stats_chips` rebuilds its
/// children whenever the view changes — one tinted chip per stat,
/// styled to match the mana-pip row visually.
#[derive(Component)]
pub struct PlayerStatsRow;

/// Flex-row container next to the player status text. `update_mana_pips`
/// rebuilds its children whenever the viewer's mana pool changes — one
/// small tinted chip per mana colour with the count inside.
#[derive(Component)]
pub struct ManaPipRow;

/// Flex-column container inside the top-right opponent panel that holds
/// one chip-row per opponent. `update_opponent_stats_rows` rebuilds the
/// children when the view changes.
#[derive(Component)]
pub struct OpponentStatsContainer;

/// Container for the opponent status strip. Marker so the
/// `update_opponent_panel_tint` system can flip the background between
/// the neutral HUD colour and the danger-red variant depending on the
/// viewer's threat state.
#[derive(Component)]
pub struct OpponentStatusPanel;

/// Container node (flex column) that holds one `Text` child per log
/// entry shown (`log::draw_log`).
#[derive(Component)]
pub struct GameLogPanel;

/// The line shown while there is nothing in the log, or nothing that is
/// looked for: empty, the log was a bare dark bar under the opponent's
/// chips that read as a broken widget (2026-12-13 screenshot read).
#[derive(Component)]
pub struct LogEmptyHint;

/// The part of the game log that scrolls.
#[derive(Component)]
pub struct GameLogScroll;

/// Outer chrome node of the game log. `position_log_below_opponents` keeps its
/// `top` just under the opponent status panel so a tall (multi-opponent,
/// wrapped) panel never overlaps the log.
#[derive(Component)]
pub struct GameLogOuterPanel;

/// The one-line stand-in for a collapsed game log (`log::toggle_game_log`).
#[derive(Component)]
pub struct GameLogStub;

/// Whether the viewer has folded the game log away.
#[derive(Resource, Default)]
pub struct GameLogCollapsed(pub bool);

#[derive(Component)]
pub struct HintText;

/// Wrapper around `HintText` that owns the dark-tinted padding. We
/// toggle this node's `Display` based on whether the hint string is
/// non-empty so the chip vanishes entirely between hints (instead of
/// rendering as an empty dark rectangle under the action buttons).
#[derive(Component)]
pub struct HintChip;

#[derive(Component)]
pub struct PassPriorityButton;

/// Inserted on the Pass button while an opponent's spell is on the
/// stack waiting for the viewer's response. `pulse_urgent_pass_button`
/// uses this marker to drive the amber pulse animation; removing it
/// lets the BG settle at whatever `update_pass_button` last wrote.
#[derive(Component)]
pub struct PassButtonUrgent;

/// Only there during the viewer's `DeclareAttackers` step, when at least one
/// creature is able to attack.
#[derive(Component)]
pub struct AttackAllButton;

/// Marker on the Text inside [`AttackAllButton`] so the label can be
/// swapped between "Attack All (A)" (empty plan → fallback to "attack
/// all eligible at next opp") and "Confirm Attack (A)" (the viewer has
/// hand-picked one or more attackers via the per-creature click flow).
#[derive(Component)]
pub struct AttackButtonLabel;

/// The viewer's own HUD panel, in the control column. (`PlayerHudPanel` is on
/// every seat's chip row.)
#[derive(Component)]
pub struct ViewerHudPanel;

/// The column at the bottom right: the prompt, the viewer's panel, the turn
/// buttons or what someone watching has in their place.
#[derive(Component)]
pub struct ControlColumn;

/// Its width, UI px.
pub const COLUMN_WIDTH: f32 = 240.0;
/// How much of the window's height the table leaves it from below, UI px: a
/// prompt of four lines, a panel with two rows of chips, the buttons, and
/// Chat and React online. With a stack over them it takes the log's place.
pub const COLUMN_ROOM: f32 = 380.0;
/// The least width of the other players' rows, UI px.
const ROWS_LEAST: f32 = 300.0;
/// The game log's least and greatest height, UI px.
pub const LOG_HEIGHT: (f32, f32) = (80.0, 420.0);

/// Where something under the turn line's panel starts, UI px from the top.
pub const UNDER_TURN_PANEL: f32 = 84.0;

/// The top row of the viewer's panel: who they are, and their life.
#[derive(Component)]
pub struct ViewerNameRow;

/// "?" beside the turn line: the shortcut sheet.
#[derive(Component)]
pub struct HelpButton;

/// "Menu" beside it: what Esc opens.
#[derive(Component)]
pub struct MenuButton;

/// Clickable "player avatar" — the per-seat HUD chip-row (the viewer's panel
/// by the hand, opponents' rows in the top-right strip). Holding
/// this component + a `Button` makes the whole row act as the player's
/// targeting hit-region.
#[derive(Component, Clone, Copy)]
pub struct PlayerHudPanel {
    pub seat: usize,
}

#[derive(Component)]
pub struct EndTurnButton;

/// Toolbar toggle for `FastForward::manual_priority` ("Auto-pass: On/Off").
#[derive(Component)]
pub struct AutoPassButton;

/// The in-turn action column (Pass / End Turn / Next Turn / Auto-pass).
#[derive(Component)]
pub struct ActionColumn;

/// Hide the in-turn actions from someone with no priority left to pass, out
/// of a pod that goes on, and from someone watching, who never had any.
/// The panel over them goes with a seat to be the viewer's.
pub fn hide_actions_when_out(
    view: Res<CurrentView>,
    mut actions: Query<&mut Node, With<ActionColumn>>,
    mut panel: Query<&mut Node, (With<ViewerHudPanel>, Without<ActionColumn>)>,
) {
    let out = view.0.as_ref().is_some_and(|cv| {
        crate::systems::watching::is_watching(cv)
            || cv.players.iter().any(|p| p.seat == cv.your_seat && p.eliminated)
    });
    let seated = view.0.as_ref().is_some_and(|cv| cv.players.iter().any(|p| p.seat == cv.your_seat));
    for mut node in &mut actions {
        crate::ui_kit::show(&mut node, !out);
    }
    for mut node in &mut panel {
        crate::ui_kit::show(&mut node, seated);
    }
}

#[derive(Component)]
pub struct AutoPassButtonLabel;

#[derive(Component)]
pub struct NextTurnButton;

/// "Report a Problem", in the Esc menu (the X key does the same).
#[derive(Component)]
pub struct ReportButton;

/// "Surrender" button in the Esc menu — concedes the match (CR 104.3a).
/// Guarded by a two-click confirm (see [`SurrenderConfirm`]) so a stray
/// click can't throw the game.
#[derive(Component)]
pub struct SurrenderButton;

/// Text label inside [`SurrenderButton`], swapped to a confirm prompt while
/// the surrender is armed.
#[derive(Component)]
pub struct SurrenderButtonLabel;

/// Two-click arming state for the Surrender button. The first click arms it
/// (and the label changes to a confirm prompt) until `armed_until`; a second
/// click before then sends the concession, and the arm lapses silently
/// otherwise so a forgotten first click can't surrender later.
#[derive(Resource, Default)]
pub struct SurrenderConfirm {
    /// `Time::elapsed_secs` after which an armed confirm expires. `None` when
    /// not armed.
    pub armed_until: Option<f32>,
}

/// Audit-mode "Mark Verified" button — only `Display::Flex` when the
/// in-game session was launched from the audit picker. Adds the card
/// to `AuditedCards` and returns to the picker.
#[derive(Component)]
pub struct AuditMarkVerifiedButton;

/// Audit-mode "Skip" button — returns to the picker without changing
/// the verified set.
#[derive(Component)]
pub struct AuditSkipButton;

/// Marker for every top-level UI node spawned while in `AppState::InGame`.
/// `OnExit(AppState::InGame)` despawns all of them so a return to the
/// menu doesn't leak the HUD on top of the menu UI, and so a follow-up
/// `OnEnter(InGame)` re-runs `setup_game_hud` from scratch without
/// stacking duplicates.
///
/// A popup that comes and goes requires it from its own marker
/// (`#[require(InGameRoot)]`), so no spawn site can leave it out.
#[derive(Component, Default)]
pub struct InGameRoot;

/// Root of the dynamic stack display panel.  Children are rebuilt each time
/// the view changes.  `Node::display` is toggled between `None` / `Flex`
/// depending on whether the stack is empty.
#[derive(Component)]
pub struct StackPanel;

/// Top-center panel showing the projected per-player life swing for the
/// current attacker/blocker assignment. `update_combat_preview_panel`
/// toggles `Node::display` and rebuilds its rows; hidden outside combat.
#[derive(Component)]
pub struct CombatPreviewPanel;

/// Marker on the text label inside `PassPriorityButton` so `update_pass_button`
/// can find it without a nested child walk.
#[derive(Component)]
pub struct PassButtonLabel;

/// (Removed: `BadgeOverlay` 2-D screen-space badges — replaced by
/// 3-D coin counters on the battlefield + an Alt-key tooltip showing
/// modified P/T and counter detail. See `systems::counter_coins`.)

#[derive(Component)]
pub struct PhaseStepLabel(pub TurnStep);

/// The End Turn and Next Turn captions, which say so while one is armed
/// (`buttons::update_turn_buttons`).
#[derive(Component, Clone, Copy)]
pub enum TurnButtonLabel {
    EndTurn,
    NextTurn,
}

/// Latched button presses collected by `poll_action_buttons` each frame,
/// consumed by `handle_game_input`.  Using a resource instead of inline
/// button queries keeps `handle_game_input` under Bevy's system-param limit.
#[derive(Resource, Default)]
pub struct ButtonState {
    pub pass: bool,
    pub attack: bool,
    pub end_turn: bool,
    pub next_turn: bool,
    pub report: bool,
    /// The press that began equipping (`handle_game_input`) is on End Turn's
    /// key too, and mustn't also end the turn.
    pub equip_took_key: bool,
    /// Seat of a `PlayerHudPanel` that was clicked this frame. `None`
    /// when no panel was clicked.
    pub player_chip: Option<usize>,
}

// ── HUD setup ─────────────────────────────────────────────────────────────────

/// A button of the control column, its caption in the middle.
pub(crate) fn action_node(height: f32) -> Node {
    Node {
        height: Val::Px(height),
        flex_shrink: 0.0,
        padding: UiRect::axes(Val::Px(7.0), Val::ZERO),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..default()
    }
}

/// A small button beside the turn line.
fn corner_button(p: &mut ChildSpawnerCommands, font: TextFont, sign: &str, marker: impl Bundle, tip: String) {
    let bg = theme::BUTTON_NEUTRAL_BG;
    let node = Node { min_width: Val::Px(24.0), padding: UiRect::horizontal(Val::Px(7.0)), ..action_node(20.0) };
    p.spawn((node, BackgroundColor(bg), HoverTint::new(bg), Button, marker, HoverTip::new(tip))).with_child((
        Text::new(sign),
        font,
        TextColor(theme::TEXT_PRIMARY),
        Pickable::IGNORE,
    ));
}

pub fn setup_game_hud(mut commands: Commands, ui_fonts: Res<UiFonts>, binds: Res<crate::keybinds::Keybinds>) {
    let tf = |size: f32| ui_fonts.tf(size);
    // Button labels name the key each action is on now (`crate::keybinds`).
    let key = |a: crate::keybinds::Action| binds.tag(a);
    use crate::keybinds::Action as A;

    // Top-left: whose turn it is and where in it, the steps as a strip under
    // it (`phase::spawn_step_strip`). High and flat, over the narrow far end
    // of the table: the steps as a list down the left edge, with the buttons
    // under it, cost a pod's cards a fifth of their size
    // (`card::framing::hud_rects`).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(10.0),
                left: Val::Px(10.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                row_gap: Val::Px(4.0),
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                ..default()
            },
            BackgroundColor(theme::hud_bg()),
            TurnPanel,
            InGameRoot,
        ))
        .with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() }).with_children(|line| {
                line.spawn((
                    Node { flex_grow: 1.0, margin: UiRect::right(Val::Px(12.0)), ..default() },
                    Text::new(""),
                    TextLayout::no_wrap(),
                    tf(16.0),
                    TextColor(theme::TEXT_PRIMARY),
                    TurnInfoText,
                    Pickable::IGNORE,
                ));
                corner_button(line, tf(12.0), "?", HelpButton, format!("{}hat the signs mean{}", if binds.fingers() { "W" } else { "Keys and w" }, key(A::ToggleHelp)));
                corner_button(line, tf(12.0), "Menu", MenuButton, binds.on_this("Settings, surrender, leave (Esc)".into()));
            });
            super::phase::spawn_step_strip(p, &ui_fonts);
        });

    // Top-right: opponent status panel. Background starts neutral and only
    // flips to the red HUD_BG_DANGER variant when the viewer is genuinely
    // threatened (see `update_opponent_panel_tint`).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(10.0),
                right: Val::Px(10.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                min_width: Val::Px(270.0),
                row_gap: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(theme::hud_bg()),
            OpponentStatusPanel,
            InGameRoot,
        ))
        .with_children(|p| {
            // `update_opponent_stats_rows` rebuilds one chip-row per opponent
            // on view changes — one visible row per seat.
            p.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    align_items: AlignItems::FlexStart,
                    ..default()
                },
                OpponentStatsContainer,
            ));
        });

    // Right side: game log, positioned just *below* the opponent panel by
    // `position_log_below_opponents` (its top tracks the panel's live height,
    // so the three wrapped Commander opponent rows can't overlap it).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(120.0),
                right: Val::Px(10.0),
                width: Val::Px(280.0),
                max_height: Val::Px(LOG_HEIGHT.1),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(theme::hud_bg()),
            GameLogOuterPanel,
            InGameRoot,
        ))
        .with_children(|p| {
            spawn_log_bar(p, &ui_fonts);
            p.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    min_height: Val::Px(0.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                crate::systems::scroll::KeepPlace::default(),
                GameLogScroll,
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new(""),
                    ui_fonts.tf(12.0),
                    TextColor(theme::text_muted()),
                    Pickable::IGNORE,
                    LogEmptyHint,
                ));
                p.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        row_gap: Val::Px(2.0),
                        ..default()
                    },
                    GameLogPanel,
                ));
                spawn_older_button(p, &ui_fonts);
            });
        });

    // The collapsed log's stub (`toggle_game_log`): hidden while the log is
    // open, and what the log shrinks to — one line, clickable to reopen.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(120.0),
                right: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::hud_bg()),
            Button,
            GameLogStub,
            InGameRoot,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new("▶ Game log"),
                ui_fonts.tf(12.0),
                TextColor(theme::text_secondary()),
                Pickable::IGNORE,
            ));
        });

    // Bottom right, by the hand: what the game asks of you, your own panel,
    // and the turn buttons. It stands on the window's lower edge, so that the
    // buttons stay where they are whatever comes and goes over them. Only
    // the in-turn actions are here: Report a Problem, Surrender and Leave are in
    // the Esc menu (`quality::setup_quality_panel`).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(10.0),
                right: Val::Px(10.0),
                width: Val::Px(COLUMN_WIDTH),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                align_items: AlignItems::Stretch,
                ..default()
            },
            ControlColumn,
            InGameRoot,
        ))
        .with_children(|column| {
            // What is on the stack, while anything is (`update_stack_panel`),
            // beside the pile of its cards (`framing::StackLane`).
            column.spawn((
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(8.0)),
                    row_gap: Val::Px(3.0),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
                StackPanel,
            ));

            // How this combat stands to go: who ends on what life, and who
            // dies (`update_combat_preview_panel`).
            column.spawn((
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                    row_gap: Val::Px(2.0),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
                CombatPreviewPanel,
                Pickable::IGNORE,
            ));

            // "Your priority — respond, or Space to pass", "Choose a target",
            // a trigger to answer. A long one grows upwards, over the table.
            column
                .spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                        display: Display::None,
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::hud_bg()),
                    HintChip,
                ))
                .with_children(|chip| {
                    chip.spawn((Node::default(), crate::mana_text::ManaText::new("", 13.0, theme::ACCENT_GOLD).wrapping(), HintText));
                });

            // The viewer's own panel, which is also where they are clicked as
            // a target. The seat is patched in by `sync_player_hud_seat` once
            // the first view arrives; the border says when it is a target
            // (`update_player_chip_target_outline`).
            column
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(6.0)),
                        row_gap: Val::Px(4.0),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::hud_bg()),
                    BorderColor::all(Color::NONE),
                    Button,
                    PlayerHudPanel { seat: usize::MAX },
                    ViewerHudPanel,
                ))
                .with_children(|p| {
                    let row = |gap: f32| Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(gap),
                        row_gap: Val::Px(4.0),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    };
                    p.spawn((Node { flex_wrap: FlexWrap::NoWrap, ..row(6.0) }, ViewerNameRow, Pickable::IGNORE));
                    p.spawn((row(4.0), PlayerStatsRow, Pickable::IGNORE));
                    p.spawn((row(3.0), ManaPipRow, Pickable::IGNORE));
                });

            column
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::hud_bg()),
                    ActionColumn,
                ))
                .with_children(|p| {
                    let caption = |words: String, size: f32| {
                        (Text::new(words), TextLayout::no_wrap(), tf(size), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)
                    };
                    let hidden = Node { display: Display::None, ..action_node(34.0) };

                    // Audit mode (`sync_audit_buttons`).
                    let (go, plain) = (theme::BUTTON_PRIMARY_BG, theme::BUTTON_NEUTRAL_BG);
                    p.spawn((hidden.clone(), BackgroundColor(go), HoverTint::new(go), Button, AuditMarkVerifiedButton))
                        .with_child(caption("Mark Verified".into(), 13.0));
                    p.spawn((hidden.clone(), BackgroundColor(plain), HoverTint::new(plain), Button, AuditSkipButton))
                        .with_child(caption("Skip".into(), 13.0));

                    // Planechase, while the die may be rolled (`update_roll_button`).
                    p.spawn((hidden.clone(), BackgroundColor(go), HoverTint::new(go), Button, super::buttons::MomirButton))
                        .with_child(caption("Make a Creature".into(), 14.0));
                    // A loop was played through (`systems::loops`).
                    p.spawn((hidden.clone(), BackgroundColor(go), HoverTint::new(go), Button, crate::systems::loops::RepeatButton))
                        .with_child(caption("Repeat That...".into(), 14.0));
                    p.spawn((hidden, BackgroundColor(go), HoverTint::new(go), Button, super::buttons::RollButton))
                        .with_child((crate::mana_text::mana_text("", 13.0, theme::TEXT_PRIMARY), super::buttons::RollLabel));

                    // While there is an attack to declare
                    // (`update_attack_all_visibility`).
                    let attack = theme::BUTTON_DANGER_BG;
                    p.spawn((
                        Node { display: Display::None, ..action_node(38.0) },
                        BackgroundColor(attack),
                        HoverTint::new(attack),
                        Button,
                        AttackAllButton,
                    ))
                    .with_child((caption(format!("Attack All{}", key(A::Attack)), 16.0), AttackButtonLabel));

                    // The one button for whatever the game waits for: pass,
                    // resolve, no blocks (`update_pass_button`).
                    p.spawn((action_node(42.0), BackgroundColor(theme::BUTTON_INFO_BG), Button, PassPriorityButton))
                        .with_child((caption(format!("Pass{}", key(A::Pass)), 17.0), PassButtonLabel));

                    // Both pass many times over, and so are smaller and look
                    // different from the one that passes once.
                    let row = Node { column_gap: Val::Px(6.0), ..default() };
                    let half = |height: f32| Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..action_node(height) };
                    p.spawn(row.clone()).with_children(|r| {
                        r.spawn((
                            half(30.0),
                            BackgroundColor(plain),
                            HoverTint::new(plain),
                            Button,
                            EndTurnButton,
                            HoverTip::new("Pass the rest of this turn. Stops when an opponent casts a spell"),
                        ))
                        .with_child((caption(format!("End Turn{}", key(A::EndTurn)), 13.0), TurnButtonLabel::EndTurn));
                        r.spawn((
                            half(30.0),
                            BackgroundColor(plain),
                            HoverTint::new(plain),
                            Button,
                            NextTurnButton,
                            HoverTip::new("Pass until your next main phase, spells and all. Stops only when you can block"),
                        ))
                        .with_child((caption(format!("Next Turn{}", key(A::NextTurn)), 13.0), TurnButtonLabel::NextTurn));
                    });
                    p.spawn(row).with_children(|r| {
                        r.spawn((
                            Node { flex_grow: 1.0, ..action_node(26.0) },
                            BackgroundColor(plain),
                            HoverTint::new(plain),
                            Button,
                            AutoPassButton,
                            HoverTip::new("On: the game passes for you where you have nothing to do. Off: it waits for you at every step"),
                        ))
                        .with_child((caption(format!("Auto-pass: On{}", key(A::HoldPriority)), 12.0), AutoPassButtonLabel));
                        // What the bot would do for you (`systems::hint_button`).
                        crate::systems::hint_button::spawn_hint_button(r, action_node(26.0), &tf, &key(A::Hint));
                        // Without its key there is room for it here, and a
                        // phone has none for the line below.
                        if binds.fingers() {
                            r.spawn((
                                action_node(26.0),
                                BackgroundColor(plain),
                                HoverTint::new(plain),
                                Button,
                                crate::systems::takeback::UndoButton,
                            ))
                            .with_child((caption("Undo".into(), 12.0), crate::systems::takeback::UndoButtonLabel));
                        }
                    });
                    if binds.fingers() {
                        return;
                    }

                    // Take back the latest action (`systems::takeback`); the
                    // caption names it, and both grey out with nothing to.
                    p.spawn((
                        Node { justify_content: JustifyContent::FlexStart, column_gap: Val::Px(6.0), overflow: Overflow::clip(), ..action_node(26.0) },
                        BackgroundColor(plain),
                        HoverTint::new(plain),
                        Button,
                        crate::systems::takeback::UndoButton,
                    ))
                    .with_children(|p| {
                        let undo = format!("Undo{}", binds.tag(A::TakeBack));
                        let names_key = crate::keybinds::names_key(A::TakeBack, "Undo ({})");
                        p.spawn((caption(undo, 12.0), names_key, crate::systems::takeback::UndoButtonLabel));
                        p.spawn((caption(String::new(), 12.0), crate::systems::takeback::UndoButtonCaption));
                    });
                });
            crate::systems::watching::spawn_watch_panel(column, &ui_fonts);
            crate::replay::spawn_replay_panel(column);
        });
}

// ── HUD text update ───────────────────────────────────────────────────────────

pub fn update_turn_text(
    view: Res<CurrentView>,
    mut q: Query<&mut Text, With<TurnInfoText>>,
) {
    let Ok(mut t) = q.single_mut() else { return };
    // Writing Text unconditionally would dirty it (re-shape/re-layout)
    // every frame; the inputs only change with the view. `is_added` covers
    // the HUD entity spawning after the last view change.
    if !view.is_changed() && !t.is_added() {
        return;
    }
    let Some(cv) = &view.0 else { return };
    // The dedicated centered Game Over modal owns the end-game UI, which a
    // replay doesn't have; the corner HUD just holds a placeholder so it
    // isn't visually empty.
    t.0 = if cv.game_over.is_some() && !cv.read_only {
        String::new()
    } else {
        let team: Vec<String> = cv.players.iter().filter(|p| cv.has_turn(p.seat)).map(|p| player_name(cv, p.seat)).collect();
        let whose = match (cv.has_turn(cv.your_seat), cv.shared_team_turns && team.len() > 1) {
            (true, true) => "Your team's turn".to_string(),
            (true, false) => "Your turn".to_string(),
            (false, true) => format!("{}'s turn", team.join(" and ")),
            (false, false) => format!("{}'s turn", player_name(cv, cv.active_player)),
        };
        // CR 500.7: a combat or an end step again, so that the turn's going
        // round once more reads.
        let again = if cv.extra_phase { " (extra)" } else { "" };
        format!("Turn {} · {}{again} · {whose}", cv.turn, step_name(cv.step))
    };
}

/// Keep the players' rows clear of the turn line: what doesn't fit beside it
/// goes on a second line of the same row.
pub fn fit_opponent_panel(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    turn: Query<&bevy::ui::ComputedNode, With<TurnPanel>>,
    mut rows: ResMut<RowsWidth>,
) {
    let (Ok(window), Ok(turn)) = (windows.single(), turn.single()) else { return };
    // The two are 10 px from their sides of the window and 8 from each other;
    // the rows' panel has 8 of its own on either side of them.
    let beside = window.width() / ui_scale.0 - turn.size().x * turn.inverse_scale_factor() - 28.0;
    rows.set_if_neq(RowsWidth((beside.max(ROWS_LEAST) - 16.0).round()));
}

/// How wide a row of the players' panel may be, UI px. It goes on each row
/// rather than on the panel, whose height is that of its rows before they wrap
/// if only the panel is held to a width.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct RowsWidth(pub f32);

impl Default for RowsWidth {
    fn default() -> Self {
        RowsWidth(ROWS_LEAST - 16.0)
    }
}

/// End the game log where the control column begins, and leave it out while
/// that has a whole stack to show and a prompt under it in a small window.
pub fn fit_log_height(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    column: Query<&bevy::ui::ComputedNode, With<ControlColumn>>,
    mut log_q: Query<(&mut Node, &mut Visibility), With<GameLogOuterPanel>>,
    mut recap_q: Query<&mut Node, (With<crate::systems::recap::OverTheLog>, Without<GameLogOuterPanel>)>,
) {
    let (Ok(window), Ok(column)) = (windows.single(), column.single()) else { return };
    let Ok((mut log, mut seen)) = log_q.single_mut() else { return };
    let Val::Px(top) = log.top else { return };
    let column = column.size().y * column.inverse_scale_factor() + 18.0;
    // The recap over the log has the first call on the room, and all there is: it is not
    // there for long enough to see the column grow and shrink.
    for mut recap in &mut recap_q {
        let Val::Px(top) = recap.top else { continue };
        let height = Val::Px((window.height() / ui_scale.0 - column - top).max(LOG_HEIGHT.0).round());
        if recap.max_height != height {
            recap.max_height = height;
        }
    }
    let room = window.height() / ui_scale.0 - column.max(COLUMN_ROOM) - top;
    let height = Val::Px(room.clamp(LOG_HEIGHT.0, LOG_HEIGHT.1).round());
    if log.max_height != height {
        log.max_height = height;
    }
    seen.set_if_neq(if room < LOG_HEIGHT.0 { Visibility::Hidden } else { Visibility::Inherited });
}
