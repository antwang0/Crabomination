//! Button polling and per-button visibility / label / pulse drivers.
//!
//! Two responsibilities:
//! * Latched-input polling — [`poll_action_buttons`] /
//!   [`poll_player_chip_clicks`] read `Changed<Interaction>` and write
//!   into [`ButtonState`], so the giant `handle_game_input` system can
//!   consume the results without holding a fan of button queries that
//!   would push it over Bevy's system-param limit.
//! * Per-button sync — visibility / label / colour / pulse for the
//!   attack-all, pass-priority, audit, and report buttons. These are
//!   small and frame-local; grouping them keeps the chrome-driver
//!   surface in one place.

use bevy::prelude::*;
use crate::ui_button::Interaction;
use crabomination::game::{GameAction, TurnStep};

use crate::net_plugin::{CurrentView, NetOutbox};
use crate::theme::{self, HoverTint};

use super::{
    AttackAllButton, AttackButtonLabel, AuditMarkVerifiedButton, AuditSkipButton,
    AutoPassButton, AutoPassButtonLabel, ButtonState, EndTurnButton, ReportButton,
    FastForward, NextTurnButton, PassButtonLabel, PassButtonUrgent,
    PassPriorityButton, PlayerHudPanel, SurrenderButton, SurrenderButtonLabel, SurrenderConfirm, TurnButtonLabel,
};

/// How long (seconds) an armed Surrender stays armed waiting for the confirm
/// second click before lapsing back to its idle label.
const SURRENDER_CONFIRM_SECS: f32 = 3.0;

// ── Button polling ───────────────────────────────────────────────────────────

/// Reads all action-button `Interaction` components and writes results into
/// `ButtonState`.  Must run before `handle_game_input` in the same frame.
pub fn poll_action_buttons(
    mut state: ResMut<ButtonState>,
    pass_btn: Query<&Interaction, (Changed<Interaction>, With<PassPriorityButton>)>,
    attack_btn: Query<&Interaction, (Changed<Interaction>, With<AttackAllButton>)>,
    end_turn_btn: Query<&Interaction, (Changed<Interaction>, With<EndTurnButton>)>,
    next_turn_btn: Query<&Interaction, (Changed<Interaction>, With<NextTurnButton>)>,
    report_btn: Query<&Interaction, (Changed<Interaction>, With<ReportButton>)>,
) {
    state.pass = pass_btn.iter().any(|i| *i == Interaction::Pressed);
    state.attack = attack_btn.iter().any(|i| *i == Interaction::Pressed);
    state.end_turn = end_turn_btn.iter().any(|i| *i == Interaction::Pressed);
    state.next_turn = next_turn_btn.iter().any(|i| *i == Interaction::Pressed);
    state.report = report_btn.iter().any(|i| *i == Interaction::Pressed);
    // Player-chip slot is reset every frame and set only when a panel
    // actually fired a Pressed transition this frame.
    state.player_chip = None;
}

/// Sibling to `poll_action_buttons` for the per-seat player chips. Lives
/// in its own system so the click-target query can hold both
/// `Changed<Interaction>` and `PlayerHudPanel` without colliding with
/// the action-button query set.
pub fn poll_player_chip_clicks(
    mut state: ResMut<ButtonState>,
    chips: Query<(&Interaction, &PlayerHudPanel), Changed<Interaction>>,
) {
    for (interaction, panel) in &chips {
        if *interaction == Interaction::Pressed {
            state.player_chip = Some(panel.seat);
            // First press wins — subsequent panels are ignored this
            // frame so two overlapping chips can't both fire.
            return;
        }
    }
}

// ── Attack All ───────────────────────────────────────────────────────────────

/// Show the Attack All button iff: it's the viewer's `DeclareAttackers`
/// step, and the server lists at least one creature able to attack
/// (`ClientView::legal_attackers`).
pub fn update_attack_all_visibility(
    view: Res<CurrentView>,
    mut q: Query<&mut Node, With<AttackAllButton>>,
) {
    let Ok(mut node) = q.single_mut() else { return };
    // Every exit compares before it writes: this runs every frame, and a
    // written `Node` is relaid out (see `theme::place_overlay`).
    let mut show = |on: bool| {
        let want = if on { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    };
    let Some(cv) = &view.0 else {
        show(false);
        return;
    };
    if cv.game_over.is_some() {
        show(false);
        return;
    }
    if !super::table_awareness::planning_attack(cv) {
        show(false);
        return;
    }
    show(super::input::attack_all(cv).next().is_some());
}

/// Swap the attack-button label depending on whether the viewer has
/// hand-picked attackers (a non-empty [`crate::game::AttackingState::plan`]).
pub fn update_attack_button_label(
    attacking: Res<crate::game::AttackingState>,
    binds: Res<crate::keybinds::Keybinds>,
    mut q: Query<&mut Text, With<AttackButtonLabel>>,
) {
    let Ok(mut text) = q.single_mut() else { return };
    let does = if attacking.plan.is_empty() { "Attack All" } else { "Confirm Attack" };
    let want = format!("{does}{}", binds.tag(crate::keybinds::Action::Attack));
    if text.0 != want {
        text.0 = want;
    }
}

// ── Pass-priority button ─────────────────────────────────────────────────────

/// What the pass button does now, as it says itself. `blocks` are the blocks picked and
/// not yet declared, if they are to be.
pub fn pass_does(cv: &crabomination::net::ClientView, blocks: Option<&[(crabomination::card::CardId, crabomination::card::CardId)]>) -> &'static str {
    match blocks.filter(|_| cv.step == TurnStep::DeclareBlockers && cv.declares_blocks(cv.your_seat)) {
        Some([]) => "No blocks",
        Some(_) => "Block",
        None if !cv.stack.is_empty() => "Resolve",
        None if super::table_awareness::planning_attack(cv) => "No attack",
        None => "Pass",
    }
}

/// Update the Pass Priority button's background color and label to reflect
/// whether the viewer has priority and what the stack looks like.
pub fn update_pass_button(
    binds: Res<crate::keybinds::Keybinds>,
    mut commands: Commands,
    view: Res<CurrentView>,
    blocking: Res<crate::game::BlockingState>,
    mut btn_q: Query<(Entity, &mut BackgroundColor), With<PassPriorityButton>>,
    mut label_q: Query<&mut Text, With<PassButtonLabel>>,
) {
    if !view.is_changed() && !binds.is_changed() && !blocking.is_changed() {
        return;
    }
    let Ok((btn_entity, mut bg)) = btn_q.single_mut() else { return };
    let Ok(mut label) = label_q.single_mut() else { return };

    let Some(cv) = &view.0 else { return };

    let your_priority = cv.you_act();

    use crabomination::net::{StackItemKind, StackItemView};
    let top_is_opp_spell = cv.stack.last().is_some_and(|item| {
        matches!(item,
            StackItemView::Known(k)
            if k.controller != cv.your_seat && k.kind == StackItemKind::Spell
        )
    });

    // Pick the new background based on priority + stack state, then write
    // it once. Track whether the urgent-pulse marker should be present so
    // we add/remove it in a single place. Refresh `HoverTint` to match the
    // new idle colour — the button's BG is state-driven, so we maintain
    // hover affordance manually instead of attaching a static `HoverTint`
    // at spawn time (which would fight the swaps).
    let key = binds.tag(crate::keybinds::Action::Pass);
    let does = pass_does(cv, (!blocking.declared).then_some(&blocking.assignments));
    let (new_bg, urgent) = match does {
        _ if !your_priority => (theme::BUTTON_DISABLED_BG, false),
        "Resolve" if top_is_opp_spell => (theme::BUTTON_URGENT_BG, true),
        "Resolve" | "Block" | "No blocks" => (theme::BUTTON_PRIMARY_BG, false),
        _ => (theme::BUTTON_INFO_BG, false),
    };
    let new_label = if your_priority { format!("{does}{key}") } else { "Waiting…".into() };
    *bg = BackgroundColor(new_bg);
    label.0 = new_label;
    let mut entity = commands.entity(btn_entity);
    // Skip `HoverTint` for the urgent state — `pulse_urgent_pass_button`
    // is animating the BG alpha and HoverTint would clobber it on every
    // hover event.
    if urgent {
        entity.insert(PassButtonUrgent);
        entity.remove::<HoverTint>();
    } else {
        entity.remove::<PassButtonUrgent>();
        entity.insert(HoverTint::new(new_bg));
    }
}

/// Alpha-pulse the Pass button while it's in its urgent (amber) state
/// so an opponent's pending spell catches the eye. Sine wave with a
/// 1.2 s period; alpha never drops below 0.55 so the button stays
/// readable at the dim end of the cycle.
pub fn pulse_urgent_pass_button(
    time: Res<Time>,
    mut q: Query<&mut BackgroundColor, With<PassButtonUrgent>>,
) {
    let Ok(mut bg) = q.single_mut() else { return };
    let phase = (time.elapsed_secs() * std::f32::consts::TAU / 1.2).sin();
    let alpha = 0.775 + 0.225 * phase;
    let mut c = theme::BUTTON_URGENT_BG.to_srgba();
    c.alpha = alpha;
    *bg = BackgroundColor(Color::Srgba(c));
}

// ── Audit buttons ────────────────────────────────────────────────────────────

/// Show / hide the audit-mode HUD buttons based on whether the active
/// session was launched from the audit picker. `AuditTarget.0` carries
/// the card name when in audit mode.
pub fn sync_audit_buttons(
    target: Res<crate::audit::AuditTarget>,
    mut verified_q: Query<
        &mut Node,
        (
            With<AuditMarkVerifiedButton>,
            Without<AuditSkipButton>,
        ),
    >,
    mut skip_q: Query<
        &mut Node,
        (
            With<AuditSkipButton>,
            Without<AuditMarkVerifiedButton>,
        ),
    >,
) {
    if !target.is_changed() {
        return;
    }
    let visible = if target.0.is_some() { Display::Flex } else { Display::None };
    if let Ok(mut n) = verified_q.single_mut() {
        n.display = visible;
    }
    if let Ok(mut n) = skip_q.single_mut() {
        n.display = visible;
    }
}

/// Audit-mode click handlers. "Mark Verified" persists the current
/// audit target into `AuditedCards` and exits to the picker; "Skip"
/// exits without changing the set.
pub fn handle_audit_buttons(
    mut next_state: ResMut<NextState<crate::menu::AppState>>,
    mut target: ResMut<crate::audit::AuditTarget>,
    mut verified: ResMut<crate::audit::AuditedCards>,
    verified_btn: Query<&Interaction, (Changed<Interaction>, With<AuditMarkVerifiedButton>)>,
    skip_btn: Query<&Interaction, (Changed<Interaction>, With<AuditSkipButton>)>,
) {
    let pressed_verified = verified_btn.iter().any(|i| *i == Interaction::Pressed);
    let pressed_skip = skip_btn.iter().any(|i| *i == Interaction::Pressed);
    if !(pressed_verified || pressed_skip) {
        return;
    }
    if pressed_verified
        && let Some(name) = target.0.clone()
    {
        crate::audit::mark_verified(&mut verified, name);
    }
    // Either action returns to the picker; clear the target so the
    // HUD buttons hide on the next sync.
    target.0 = None;
    next_state.set(crate::menu::AppState::Audit);
}

// ── End Turn / Next Turn ─────────────────────────────────────────────────────

/// Light End Turn or Next Turn, and have it say so, while it is passing for
/// the player: pressed before their window comes, nothing else shows that
/// it took.
pub fn update_turn_buttons(
    ff: Res<FastForward>,
    view: Res<CurrentView>,
    binds: Res<crate::keybinds::Keybinds>,
    mut labels: Query<(&mut Text, &TurnButtonLabel, &ChildOf)>,
    mut buttons: Query<(&mut HoverTint, &mut BackgroundColor)>,
) {
    use crate::keybinds::Action;
    let turn = view.0.as_ref().map(|cv| cv.turn);
    for (mut text, which, parent) in &mut labels {
        let (name, lit, action, on) = match which {
            TurnButtonLabel::EndTurn => ("End Turn", "Ending", Action::EndTurn, ff.end_turn.is_some() && ff.end_turn == turn),
            TurnButtonLabel::NextTurn => ("Next Turn", "Skipping", Action::NextTurn, ff.next_turn.is_some()),
        };
        let want = format!("{}{}", if on { format!("{lit}…") } else { name.to_string() }, binds.tag(action));
        if text.0 != want {
            text.0 = want;
        }
        let idle = if on { theme::BUTTON_PRIMARY_BG } else { theme::BUTTON_NEUTRAL_BG };
        if let Ok((mut tint, mut bg)) = buttons.get_mut(parent.parent())
            && tint.idle != idle
        {
            *tint = HoverTint::new(idle);
            bg.0 = idle;
        }
    }
}

// ── Auto-pass toggle ─────────────────────────────────────────────────────────

/// Toggle `FastForward::manual_priority` from the toolbar button or the `H`
/// key ("hold priority"). While on, `auto_advance_p0` never passes for the
/// player and every priority window is manual.
pub fn handle_auto_pass_toggle(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    mut ff: ResMut<FastForward>,
    btn: Query<&Interaction, (Changed<Interaction>, With<AutoPassButton>)>,
    mut label_q: Query<&mut Text, With<AutoPassButtonLabel>>,
    replay: Option<Res<crate::replay::Replay>>,
) {
    // `H` is for the hands in a replay.
    let key = replay.is_none()
        && !text_input.typing()
        && binds.just_pressed(&keyboard, crate::keybinds::Action::HoldPriority);
    let pressed = btn.iter().any(|i| *i == Interaction::Pressed);
    if key || pressed {
        ff.manual_priority = !ff.manual_priority;
    }
    let key = binds.tag(crate::keybinds::Action::HoldPriority);
    let want = format!("Auto-pass: {}{key}", if ff.manual_priority { "Off" } else { "On" });
    if let Ok(mut t) = label_q.single_mut()
        && t.0 != want
    {
        t.0 = want;
    }
}

// ── Report a problem ─────────────────────────────────────────────────────────

/// `X`, or the button in the Esc menu, opens `systems::report`.
///
/// Not in `handle_game_input`: that stops early without a view, an outbox, or
/// with a decision pending, which is when something is likely to be wrong.
pub fn handle_report_key(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    btns: Res<ButtonState>,
    mut state: ResMut<crate::systems::report::ReportState>,
    // NOT `TextInputGuard` — it reads `ReportState`, and a system
    // cannot hold `ResMut<T>` and `Res<T>` at once (Bevy B0002, a startup
    // panic that still compiles). `state.active` is the same check the
    // guard's third field would have made.
    debug_console: Res<crate::systems::debug_console::DebugConsoleState>,
    chat: Res<crate::systems::chat::ChatInputState>,
    auto_rematch: Res<crate::systems::game_over::AutoRematchState>,
    fields: Res<crate::ui_kit::FieldFocus>,
    mut settings: ResMut<crate::systems::quality::SettingsOpen>,
) {
    if state.active || debug_console.card_input_focused || chat.open || auto_rematch.focused || fields.has_keys() {
        return;
    }
    if binds.just_pressed(&keyboard, crate::keybinds::Action::ExportState) || btns.report {
        // The button is in the Esc menu, which draws over the prompt.
        settings.0 = false;
        crate::systems::report::open(&mut state);
    }
}

// ── Planar die ───────────────────────────────────────────────────────────────

/// Rolls the planar die, and says for how much. There while it may be rolled.
#[derive(Component)]
pub struct RollButton;
#[derive(Component)]
pub struct RollLabel;

pub fn update_roll_button(
    view: Res<CurrentView>,
    binds: Res<crate::keybinds::Keybinds>,
    mut buttons: Query<&mut Node, With<RollButton>>,
    mut labels: Query<&mut crate::mana_text::ManaText, With<RollLabel>>,
) {
    let cost = view.0.as_ref().and_then(|cv| cv.planar.as_ref()).filter(|p| p.can_roll).map(|p| p.roll_cost);
    for mut node in &mut buttons {
        crate::ui_kit::show(&mut node, cost.is_some());
    }
    let Some(cost) = cost else { return };
    let key = binds.tag(crate::keybinds::Action::PlanarDie);
    let label = if cost == 0 { format!("Roll Planar Die{key}") } else { format!("Roll Planar Die{key} {{{cost}}}") };
    for mut text in &mut labels {
        if text.text() != label {
            text.set(&label);
        }
    }
}

/// CR 901.9 — the button or `P` (`Action::PlanarDie`) rolls the planar die in a
/// Planechase game. A special action, so it needs no target UI; the key is
/// inert when the engine wouldn't accept the roll.
pub fn handle_planar_die_keypress(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    pressed: Query<&Interaction, (Changed<Interaction>, With<RollButton>)>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    text_input: crate::systems::input_guard::TextInputGuard,
) {
    let key = !text_input.typing() && binds.just_pressed(&keyboard, crate::keybinds::Action::PlanarDie);
    if !key && !pressed.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    let Some(outbox) = &outbox else { return };
    if view.0.as_ref().and_then(|cv| cv.planar.as_ref()).is_some_and(|p| p.can_roll) {
        outbox.submit(GameAction::RollPlanarDie);
    }
}

// ── Momir ────────────────────────────────────────────────────────────────────

/// Has the player's avatar make a creature, in a game of Momir. There while it may.
#[derive(Component)]
pub struct MomirButton;

pub fn update_momir_button(
    view: Res<CurrentView>,
    pressed: Query<&Interaction, (Changed<Interaction>, With<MomirButton>)>,
    mut buttons: Query<&mut Node, With<MomirButton>>,
    outbox: Option<Res<NetOutbox>>,
) {
    let avatar = view.0.as_ref().and_then(|cv| cv.momir);
    for mut node in &mut buttons {
        crate::ui_kit::show(&mut node, avatar.is_some());
    }
    if let (Some(card_id), Some(outbox)) = (avatar, outbox)
        && pressed.iter().any(|i| *i == Interaction::Pressed)
    {
        // The game asks for how much.
        let (target, additional_targets, mode, x_value) = (None, Vec::new(), None, None);
        outbox.submit(GameAction::ActivateAbility { card_id, ability_index: 0, target, additional_targets, x_value, mode });
    }
}

// ── Hidden agenda ────────────────────────────────────────────────────────────

/// CR 116.2j — pressing `R` (`Action::RevealAgenda`; it was `G`, which also
/// opened the graveyard) turns a face-down hidden-agenda conspiracy in your
/// command zone face up. A special action, so it needs no target UI; the key is
/// inert when nothing of yours is still face down.
pub fn handle_reveal_conspiracy_keypress(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    text_input: crate::systems::input_guard::TextInputGuard,
) {
    if text_input.typing() || !binds.just_pressed(&keyboard, crate::keybinds::Action::RevealAgenda) {
        return;
    }
    let Some(outbox) = &outbox else { return };
    let Some(cv) = view.0.as_ref() else { return };
    // A decision prompt owns the letter keys (ChooseColor reads R for red).
    if cv.pending_decision.is_some() {
        return;
    }
    if let Some(card_id) = cv
        .players
        .iter()
        .flat_map(|p| p.revealable_conspiracies.iter())
        .copied()
        .next()
    {
        outbox.submit(GameAction::RevealConspiracy { card_id });
    }
}

// ── Surrender ──────────────────────────────────────────────────────────────────

/// Drive the Esc menu's **Surrender** button — concede the game (CR
/// 104.3a). Guarded by a two-click confirm: the first press arms it (and the
/// label flips to a prompt); a second press within
/// [`SURRENDER_CONFIRM_SECS`] submits [`GameAction::Concede`] and closes the
/// menu. A lone first press lapses silently so it can't surrender a later
/// game. (Leaving the match is the menu's "Leave Game".)
pub fn handle_surrender_button(
    time: Res<Time>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    mut confirm: ResMut<SurrenderConfirm>,
    surrender_btn: Query<&Interaction, (Changed<Interaction>, With<SurrenderButton>)>,
    mut label_q: Query<&mut Text, With<SurrenderButtonLabel>>,
    mut settings: ResMut<crate::systems::quality::SettingsOpen>,
) {
    let now = time.elapsed_secs();

    // Lapse a stale arm so a forgotten first click can't surrender later.
    if let Some(until) = confirm.armed_until
        && now > until
    {
        confirm.armed_until = None;
        set_surrender_label(&mut label_q, "Surrender");
    }

    if surrender_btn.iter().any(|i| *i == Interaction::Pressed) {
        // Nothing to concede once the game is already decided, or once
        // this seat is out of a pod that goes on.
        let out = |cv: &crabomination::net::ClientView| {
            cv.players.iter().any(|p| p.seat == cv.your_seat && p.eliminated)
        };
        if view.0.as_ref().is_some_and(|cv| cv.game_over.is_some() || out(cv)) {
            return;
        }
        match confirm.armed_until {
            None => {
                confirm.armed_until = Some(now + SURRENDER_CONFIRM_SECS);
                set_surrender_label(&mut label_q, "Confirm Surrender?");
            }
            Some(_) => {
                if let Some(outbox) = &outbox {
                    outbox.submit(GameAction::Concede);
                }
                confirm.armed_until = None;
                set_surrender_label(&mut label_q, "Surrender");
                // The button lives in the Esc menu, which draws over what
                // the concession brings up: a duel's game-over screen, or in
                // a pod that goes on without you the "You're out" panel
                // (`eliminated::sync_out_panel`).
                settings.0 = false;
            }
        }
    }
}

/// Set the Surrender button's label text (idempotent — skips redundant
/// writes so it doesn't dirty change-detection every frame).
fn set_surrender_label(q: &mut Query<&mut Text, With<SurrenderButtonLabel>>, s: &str) {
    if let Ok(mut t) = q.single_mut()
        && t.0 != s
    {
        t.0 = s.to_string();
    }
}
